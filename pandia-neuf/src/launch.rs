//! Ouverture multiple façon IINA : quand plusieurs fichiers
//! arrivent d'un coup (arguments du lancement, « Ouvrir avec »,
//! sélection multiple), le premier joue et les autres attendent
//! dans la playlist, dans l'ordre donné. Logique pure, testée
//! sans fenêtre ni libmpv.

use std::collections::HashSet;
use std::path::PathBuf;

/// Borne dure : un lancement ne doit jamais noyer la playlist
/// (dossier entier passé par erreur, script fou). IINA ouvre
/// ce qu'on lui donne ; nous gardons les 500 premiers médias.
pub const MAX_LAUNCH_ITEMS: usize = 500;

/// Un élément à ouvrir : chemin ou adresse, plus le titre
/// et la durée annoncés par la liste qui le contenait
/// (`#EXTINF` M3U, `TitleN`/`LengthN` PLS) quand ils
/// existent. Le titre est déjà assaini à la lecture de la
/// liste (voir `sanitize_playlist_title`) ; absent, le
/// repli reste `queue_title` comme avant.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LaunchItem {
    pub path: String,
    pub title: Option<String>,
    pub duration_secs: Option<f64>,
    /// Groupe IPTV annoncé par la source de l'utilisateur
    /// (`group-title` EXTINF ou `#EXTGRP`), assaini comme
    /// le titre. Aucune source n'est fournie par Pandia.
    pub group: Option<String>,
    /// Source nommée de l'utilisateur : nom assaini du
    /// fichier de liste importé (sans extension), posé
    /// au dépliage pour les entrées flux/IPTV seulement.
    /// Aucune source n'est fournie par Pandia.
    pub source: Option<String>,
    /// Logo IPTV annoncé (`tvg-logo`), adresse http/https
    /// assainie sans identifiants. Jamais téléchargé par
    /// Pandia : pastille d'initiales à l'écran, adresse
    /// conservée pour l'export de la liste utilisateur.
    pub logo: Option<String>,
    /// En-têtes HTTP propres à cette chaîne, annoncés par
    /// la liste de l'utilisateur (`#EXTVLCOPT`,
    /// `#KODIPROP` ou suffixe d'adresse
    /// `|User-Agent=…&Referer=…`, voir [`HttpHeaders`]).
    /// Jamais hérités de l'entrée précédente, jamais
    /// journalisés.
    pub headers: HttpHeaders,
    /// Entrée de liste dont le fichier local est absent
    /// au moment de l'import, façon IINA : elle reste
    /// visible grisée dans la playlist, non lisible,
    /// retirable, jamais comptée ignorée en silence.
    /// `false` = présent vérifié ou pas encore vérifié
    /// (sélection directe) ; une adresse réseau n'est
    /// jamais « absente » ici, libmpv tranchera.
    pub missing: bool,
}

impl LaunchItem {
    pub fn new(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            title: None,
            duration_secs: None,
            group: None,
            source: None,
            logo: None,
            headers: HttpHeaders::default(),
            missing: false,
        }
    }

    /// Titre à afficher : celui de la liste, sinon le
    /// repli historique (nom de fichier, adresse sans
    /// identifiants).
    pub fn display_title(&self) -> String {
        // Fichier local sans vrai titre de liste : titre
        // propre façon accueil (queue de release coupée),
        // jamais le nom brut dans la playlist (capture
        // Redouane 22 déc.). Adresse réseau et titre de
        // liste IPTV/PLS : inchangés.
        if !is_stream_url(&self.path) {
            if let Some(clean) =
                crate::menus::home_media_label(&self.path, self.title.as_deref())
            {
                return clean;
            }
        }
        match &self.title {
            Some(title) if !title.trim().is_empty() => title.clone(),
            _ => queue_title(&self.path),
        }
    }
}

/// En-têtes HTTP d'une chaîne, tels qu'annoncés par la
/// liste propre à l'utilisateur : agent utilisateur et
/// référent seulement. Aucun autre en-tête n'est repris
/// (`Cookie`, `Authorization`… d'un `#KODIPROP` ou d'un
/// suffixe d'adresse sont ignorés : secrets, hors
/// périmètre). Valeurs déjà
/// assainies à la lecture ([`sanitize_user_agent`],
/// [`sanitize_referrer`]) et réassainies à chaque usage
/// (playlist, export, `loadfile`) en défense en
/// profondeur. `Debug` ne montre jamais les valeurs :
/// un journal ou un message d'erreur ne doit pas les
/// recopier.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct HttpHeaders {
    pub user_agent: Option<String>,
    pub referrer: Option<String>,
}

impl std::fmt::Debug for HttpHeaders {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Présence seulement, jamais les valeurs.
        f.debug_struct("HttpHeaders")
            .field("user_agent", &self.user_agent.as_ref().map(|_| "<présent>"))
            .field("referrer", &self.referrer.as_ref().map(|_| "<présent>"))
            .finish()
    }
}

impl HttpHeaders {
    pub const EMPTY: Self = Self { user_agent: None, referrer: None };

    pub fn is_empty(&self) -> bool {
        self.user_agent.is_none() && self.referrer.is_none()
    }

    /// Copie réassainie (bornes, contrôles, référent
    /// http/https sans identifiants).
    pub fn sanitized(&self) -> Self {
        Self {
            user_agent: self.user_agent.as_deref()
                .and_then(sanitize_user_agent),
            referrer: self.referrer.as_deref()
                .and_then(sanitize_referrer),
        }
    }

    /// Complète les champs absents depuis `other`, sans
    /// jamais écraser une valeur déjà là (première
    /// occurrence gagnante, comme titre et groupe).
    /// Rend `true` si un champ a été complété.
    pub fn fill_missing_from(&mut self, other: &HttpHeaders) -> bool {
        let other = other.sanitized();
        let mut filled = false;
        if self.user_agent.is_none() && other.user_agent.is_some() {
            self.user_agent = other.user_agent;
            filled = true;
        }
        if self.referrer.is_none() && other.referrer.is_some() {
            self.referrer = other.referrer;
            filled = true;
        }
        filled
    }

    /// Options par fichier libmpv (`loadfile`, 4e
    /// argument depuis mpv 0.38, le 3e valant `-1`) :
    /// `user-agent=…,referrer=…`, posées pendant la
    /// lecture de ce seul élément puis restaurées par
    /// libmpv à la fin (options par fichier du manuel
    /// mpv) — aucun en-tête ne fuit vers l'élément
    /// suivant, qui porte les siens ou aucun. Chaque
    /// valeur est quotée en longueur fixe `%<octets>%…`
    /// (syntaxe du manuel mpv pour les sous-options) :
    /// virgules, deux-points, espaces et `%` d'un agent
    /// utilisateur ne découpent jamais la liste.
    /// `None` si aucun en-tête valide.
    pub fn mpv_options(&self) -> Option<String> {
        let clean = self.sanitized();
        let mut parts: Vec<String> = Vec::new();
        if let Some(ua) = &clean.user_agent {
            parts.push(format!("user-agent=%{}%{ua}", ua.len()));
        }
        if let Some(referrer) = &clean.referrer {
            parts.push(format!("referrer=%{}%{referrer}", referrer.len()));
        }
        if parts.is_empty() { None } else { Some(parts.join(",")) }
    }
}

/// Bornes des en-têtes repris d'une liste : un agent
/// utilisateur réel tient largement en 512 caractères,
/// un référent en 2048 ; au-delà, la valeur entière est
/// écartée (jamais tronquée en silence, un en-tête coupé
/// ne sert à rien et pourrait fuiter un morceau).
pub const MAX_USER_AGENT_CHARS: usize = 512;
pub const MAX_REFERRER_CHARS: usize = 2048;

/// Assainit un agent utilisateur venu d'une liste :
/// bord retiré, tout caractère de contrôle (sauts de
/// ligne compris, injection d'en-tête ou de fausse
/// entrée `.m3u`) rejette la valeur entière, longueur
/// bornée, identifiants d'une éventuelle adresse
/// recopiée retirés comme pour un titre.
pub fn sanitize_user_agent(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.is_empty()
        || value.chars().count() > MAX_USER_AGENT_CHARS
        || value.chars().any(|c| c.is_control())
    {
        return None;
    }
    let value = scrub_url_userinfo(value);
    let value = value.trim();
    if value.is_empty() { None } else { Some(value.to_string()) }
}

/// Assainit un référent venu d'une liste : adresse
/// http/https seulement (même validation que
/// [`is_browser_url`] : aucun blanc, contrôle ni
/// caractère d'injection), longueur bornée, aucun
/// identifiant dans l'autorité (un `user:secret@` ne
/// part ni vers le serveur de la chaîne, ni dans un
/// export), fragment retiré (jamais envoyé en en-tête
/// `Referer` par un navigateur).
pub fn sanitize_referrer(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.chars().count() > MAX_REFERRER_CHARS
        || !is_browser_url(value)
    {
        return None;
    }
    let (_, rest) = value.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return None;
    }
    Some(value.split('#').next().unwrap_or(value).to_string())
}

/// Adresse http/https (les seuls flux où un en-tête
/// HTTP a un sens ; rtsp/rtmp et fichiers locaux n'en
/// reçoivent jamais).
pub fn is_http_url(s: &str) -> bool {
    let lower = s.trim().to_ascii_lowercase();
    ["http://", "https://"].iter()
        .any(|p| lower.starts_with(p) && lower.len() > p.len())
}

/// Arguments `loadfile` libmpv pour un élément :
/// `loadfile <adresse> <flags>`, plus `-1 <options>`
/// (indice d'insertion ignoré, options par fichier,
/// syntaxe mpv 0.38+) seulement si l'adresse est
/// http/https et porte des en-têtes valides. Sans
/// en-tête, la forme historique à trois arguments est
/// inchangée. Aucune option globale n'est posée :
/// rien à restaurer à la main, rien qui fuie vers
/// l'élément suivant.
pub fn mpv_loadfile_args(
    path: &str,
    flags: &str,
    headers: &HttpHeaders,
) -> Vec<String> {
    let mut args = vec![
        "loadfile".to_string(), path.to_string(), flags.to_string()];
    if is_http_url(path) {
        if let Some(options) = headers.mpv_options() {
            args.push("-1".to_string());
            args.push(options);
        }
    }
    args
}

/// Arguments `loadfile … insert-at <index> <options>`
/// (mpv 0.38+) : réinsère un élément déjà en playlist
/// libmpv à la même place, avec ses en-têtes par
/// fichier, sans toucher à la lecture en cours d'un
/// autre élément. Même garde http/https que
/// [`mpv_loadfile_args`].
pub fn mpv_loadfile_insert_at_args(
    path: &str,
    index: usize,
    headers: &HttpHeaders,
) -> Vec<String> {
    let mut args = vec![
        "loadfile".to_string(), path.to_string(),
        "insert-at".to_string(), index.to_string()];
    if is_http_url(path) {
        if let Some(options) = headers.mpv_options() {
            args.push(options);
        }
    }
    args
}

/// Longueur maximale d'un titre de liste gardé : un titre
/// d'épisode tient largement, un fichier piégé ne doit pas
/// gonfler l'interface ni l'export.
pub const MAX_PLAYLIST_TITLE_CHARS: usize = 300;

/// Assainit un titre venu d'une liste (ou destiné à
/// l'export) : caractères de contrôle (sauts de ligne
/// compris, qui injecteraient de fausses entrées dans un
/// `.m3u` réenregistré) remplacés par des espaces, espaces
/// de bord retirés, longueur bornée, et identifiants
/// d'adresse retirés — un titre `#EXTINF` qui recopierait
/// `https://user:secret@hôte/…` ne doit pas réintroduire
/// le secret que `queue_title` retire de l'adresse
/// elle-même. Vide après nettoyage = `None` (repli).
pub fn sanitize_playlist_title(raw: &str) -> Option<String> {
    let cleaned: String = raw.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let scrubbed = scrub_url_userinfo(&cleaned);
    let title: String = scrubbed.trim().chars()
        .take(MAX_PLAYLIST_TITLE_CHARS).collect();
    let title = title.trim_end().to_string();
    if title.is_empty() { None } else { Some(title) }
}

/// Retire le `user:secret@` de l'autorité de chaque
/// adresse `schéma://…` présente dans le texte. Un `@`
/// dans le chemin, la query ou un titre ordinaire
/// (« Rencontre @ Paris ») reste intact.
fn scrub_url_userinfo(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find("://") {
        let (before, after) = rest.split_at(pos + 3);
        out.push_str(before);
        let authority_end = after.find(|c: char| {
            c == '/' || c == '?' || c == '#' || c.is_whitespace()
        }).unwrap_or(after.len());
        let (authority, tail) = after.split_at(authority_end);
        out.push_str(authority.rsplit('@').next().unwrap_or(authority));
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// Durée annoncée par une liste : `-1` (inconnue, la
/// convention EXTINF/PLS), 0, négative, non finie ou
/// absurdement grande = inconnue, jamais affichée ni
/// réexportée comme un fait.
/// Borne commune import/export d'une durée annoncée
/// (~115 jours) : l'export ne doit pas écrire une durée
/// que la réouverture rejetterait comme inconnue.
pub const MAX_PLAYLIST_DURATION_SECS: f64 = 10_000_000.0;

fn playlist_duration(raw: &str) -> Option<f64> {
    let value: f64 = raw.trim().parse().ok()?;
    (value.is_finite() && value > 0.0
        && value <= MAX_PLAYLIST_DURATION_SECS)
        .then_some(value)
}

/// Médias ouvrables, alignés exactement sur les
/// associations Windows proposées (`install::ASSOCIATIONS`,
/// familles vidéo/audio) : un type enregistré dans
/// « Ouvrir avec »/SupportedTypes (`.3gp` compris) doit
/// s'ouvrir au double-clic et alimenter les récents
/// Shell, jamais être écarté ici. Les listes
/// `.m3u`/`.m3u8`/`.pls` sont à part
/// (`PLAYLIST_EXTENSIONS`, dépliées, jamais un média).
/// Égalité des listes gardée par test
/// (`install::tests::extensions_recentes_et_associations_alignees`).
pub const MEDIA_EXTENSIONS: &[&str] = &[
    "mkv", "mp4", "m4v", "avi", "mov", "webm", "ts", "m2ts", "mpg", "mpeg", "wmv", "flv",
    "3gp", "mp3", "flac", "ogg", "oga", "m4a", "wav", "opus", "aac", "wma",
];

/// Une adresse réseau ouvrable telle quelle (http/https/rtsp/rtmp).
pub fn is_stream_url(s: &str) -> bool {
    let lower = s.trim().to_ascii_lowercase();
    ["http://", "https://", "rtsp://", "rtmp://"]
        .iter()
        .any(|p| lower.starts_with(p) && lower.len() > p.len())
}

/// Adresse ouvrable dans le navigateur système :
/// http/https seulement (jamais rtsp/rtmp, jamais un
/// schéma étranger ou un fichier), hôte présent, aucun
/// blanc ni caractère de contrôle (rien à injecter
/// dans l'appel système). Validation avant tout
/// `ShellExecute`/`open`/`xdg-open`.
pub fn is_browser_url(s: &str) -> bool {
    let clean = s.trim();
    if clean.is_empty()
        || clean.chars().any(|c| {
            c.is_whitespace() || c.is_control()
                || matches!(c, '"' | '<' | '>' | '\\' | '^' | '`' | '{' | '|' | '}')
        })
    {
        return false;
    }
    let lower = clean.to_ascii_lowercase();
    let Some(rest) = ["http://", "https://"].iter()
        .find_map(|p| lower.strip_prefix(p))
    else {
        return false;
    };
    // Hôte : avant le premier / ? # , non vide, sans
    // arobase terminal ni point seul.
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or("");
    !host.is_empty() && host != "." && !host.starts_with(':')
}

/// Ouvre une adresse http/https validée dans le
/// navigateur par défaut. Refus net hors
/// [`is_browser_url`] : aucun appel système tenté.
pub fn open_in_browser(url: &str) -> Result<(), String> {
    if !is_browser_url(url) {
        return Err(
            "Adresse non ouvrable dans le navigateur (http/https seulement)"
                .into());
    }
    let clean = url.trim();
    #[cfg(windows)]
    {
        crate::default_apps::shell_execute_open(clean)
            .map_err(|code| format!(
                "Ouverture dans le navigateur impossible (erreur Windows {code})"))
    }
    #[cfg(not(windows))]
    {
        #[cfg(target_os = "macos")]
        let program = "open";
        #[cfg(not(target_os = "macos"))]
        let program = "xdg-open";
        std::process::Command::new(program)
            .arg(clean)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|e| format!(
                "Ouverture dans le navigateur impossible : {e}"))
    }
}

/// Ce chemin désigne-t-il un fichier local absent ?
/// Une adresse réseau n'est jamais « absente » sans
/// l'avoir essayée : seul libmpv tranche. `exists` est
/// injecté comme dans le dépliage des listes.
pub fn is_local_missing(
    path: &str,
    exists: impl Fn(&str) -> bool,
) -> bool {
    !is_stream_url(path) && !exists(path)
}

/// Chemin réseau UNC (`\\serveur\partage\…` ou forme
/// `//serveur/…`) : revérifier son existence peut
/// bloquer longtemps si le serveur ne répond pas, donc
/// les revérifications en masse (rafraîchissement de la
/// sidebar) le sautent ; l'import et le clic, eux,
/// vérifient toujours.
pub fn is_unc_path(path: &str) -> bool {
    // Forme étendue `\\?\UNC\serveur\…` comprise ;
    // `\\?\C:\…` est un chemin local étendu, pas un UNC.
    if let Some(rest) = path.strip_prefix("\\\\?\\") {
        return rest.len() >= 4
            && rest[..4].eq_ignore_ascii_case("UNC\\");
    }
    path.starts_with("\\\\") || path.starts_with("//")
}

/// Lettre d'un chemin Windows enraciné (`Z:\\…` ou
/// `Z:/…`), en majuscule. `Z:relatif` (relatif au
/// dossier courant du lecteur Z) et les chemins sans
/// lettre rendent `None` : seuls les chemins enracinés
/// désignent sans ambiguïté un lecteur à interroger.
pub fn drive_letter_root(path: &str) -> Option<char> {
    // Préfixe étendu `\\?\Z:\…` : la lettre suit.
    let path = path.strip_prefix("\\\\?\\").unwrap_or(path);
    let mut chars = path.chars();
    let letter = chars.next()?;
    if !letter.is_ascii_alphabetic()
        || chars.next() != Some(':')
        || !matches!(chars.next(), Some('\\') | Some('/'))
    {
        return None;
    }
    Some(letter.to_ascii_uppercase())
}

/// Chemin réseau au sens revérification : UNC, ou lettre
/// de lecteur mappée sur un partage (NAS monté en `Z:`),
/// dont l'existence peut bloquer aussi longtemps qu'un
/// UNC si le serveur est muet. `is_remote_drive` est
/// injecté (Windows : `GetDriveTypeW` = `DRIVE_REMOTE`)
/// pour garder la logique pure et testable.
pub fn is_network_path(
    path: &str,
    is_remote_drive: impl Fn(char) -> bool,
) -> bool {
    is_unc_path(path)
        || drive_letter_root(path).is_some_and(is_remote_drive)
}

/// Verdict `GetDriveTypeW` (winbase.h) → chemin réseau ?
/// Conservateur : `DRIVE_REMOTE` (4) bien sûr, mais aussi
/// `DRIVE_NO_ROOT_DIR` (1) et `DRIVE_UNKNOWN` (0) — une
/// lettre mappée dont le NAS est tombé ou la session SMB
/// expirée peut répondre « pas de racine » au lieu de
/// « distant », et la classer locale enverrait le contrôle
/// d'existence sur le thread interface, exactement le
/// blocage à éviter. Une lettre sans aucun lecteur part
/// donc aussi en arrière-plan : son contrôle échoue vite,
/// sans conséquence. Seuls les types locaux connus
/// (amovible 2, fixe 3, CD-ROM 5, RAM 6) restent locaux.
pub fn drive_type_is_network(drive_type: u32) -> bool {
    !matches!(drive_type, 2 | 3 | 5 | 6)
}

/// Bornes de la revérification réseau en arrière-plan.
/// Un contrôle qui dépasse le timeout libère son slot
/// (le NAS muet ne bloque plus les 8 places pour
/// toujours), mais son thread, lui, peut rester pendu
/// dans l'appel système : il devient un « zombie »
/// compté, et au-delà du plafond aucun nouveau contrôle
/// réseau ne part tant qu'un zombie n'est pas revenu —
/// sinon chaque affichage empilerait des threads pendus
/// sans fin. Le chemin expiré attend en plus un
/// refroidissement avant d'être re-contrôlé, pour ne pas
/// marteler un serveur muet à chaque affichage.
pub const NETWORK_RECHECK_TIMEOUT: std::time::Duration =
    std::time::Duration::from_secs(10);
pub const NETWORK_RECHECK_COOLDOWN: std::time::Duration =
    std::time::Duration::from_secs(60);
pub const MAX_NETWORK_RECHECK_IN_FLIGHT: usize = 8;
pub const MAX_NETWORK_RECHECK_ZOMBIES: usize = 16;
/// Amnistie d'un zombie : passé ce délai, son thread est
/// présumé ne jamais revenir (appel système pendu) et il
/// cesse de compter contre le plafond — sinon 16 threads
/// pendus fermeraient les revérifications réseau pour
/// toute la session, NAS revenu ou non. Le prix est borné :
/// au pire 16 threads pendus de plus par tranche
/// d'amnistie, et un zombie amnistié qui reviendrait quand
/// même est simplement inconnu (résultat jeté).
pub const NETWORK_RECHECK_ZOMBIE_AMNESTY: std::time::Duration =
    std::time::Duration::from_secs(180);

/// Issue d'un contrôle réseau revenu : frais (slot
/// toujours à lui, résultat applicable), zombie (slot
/// déjà expiré, résultat à jeter sans toucher un
/// éventuel contrôle plus récent du même chemin), ou
/// inconnu (jamais lancé ici, résultat à jeter).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetworkRecheckOutcome {
    Fresh,
    Zombie,
    Unknown,
}

/// Garde pure des contrôles réseau en vol : slots bornés,
/// expiration au timeout, refroidissement par chemin,
/// plafond de zombies, générations pour qu'un résultat
/// tardif ne libère ni n'écrase jamais un contrôle plus
/// récent du même chemin. Aucun thread ni IO ici :
/// l'appelant lance les contrôles hors de tout emprunt
/// et rapporte `(chemin, génération)` à leur retour.
#[derive(Clone, Debug, Default)]
pub struct NetworkRecheckGate {
    in_flight: std::collections::HashMap<String, (u64, std::time::Instant)>,
    zombies: std::collections::HashMap<(String, u64), std::time::Instant>,
    cooldown_until: std::collections::HashMap<String, std::time::Instant>,
    next_generation: u64,
}

impl NetworkRecheckGate {
    /// Expire les contrôles plus vieux que le timeout :
    /// slots libérés, threads comptés zombies, chemins
    /// en refroidissement. Rend les chemins expirés.
    /// Purge aussi les refroidissements écoulés pour que
    /// la table ne grossisse pas sans fin.
    pub fn expire(&mut self, now: std::time::Instant) -> Vec<String> {
        self.cooldown_until.retain(|_, until| *until > now);
        // Amnistie : les zombies trop vieux ne comptent
        // plus contre le plafond (voir la constante).
        self.zombies.retain(|_, since| {
            now.checked_duration_since(*since)
                .is_some_and(|age| age < NETWORK_RECHECK_ZOMBIE_AMNESTY)
        });
        let expired: Vec<String> = self.in_flight.iter()
            .filter(|(_, (_, started))| {
                now.checked_duration_since(*started)
                    .is_some_and(|age| age >= NETWORK_RECHECK_TIMEOUT)
            })
            .map(|(path, _)| path.clone())
            .collect();
        for path in &expired {
            if let Some((generation, _)) = self.in_flight.remove(path) {
                self.zombies.insert((path.clone(), generation), now);
                self.cooldown_until.insert(
                    path.clone(), now + NETWORK_RECHECK_COOLDOWN);
            }
        }
        expired
    }

    /// Nombre de nouveaux contrôles lançables maintenant :
    /// slots libres, mais zéro si les zombies ont atteint
    /// le plafond (threads pendus bornés, pas d'empilement).
    pub fn budget(&self) -> usize {
        if self.zombies.len() >= MAX_NETWORK_RECHECK_ZOMBIES {
            0
        } else {
            MAX_NETWORK_RECHECK_IN_FLIGHT
                .saturating_sub(self.in_flight.len())
        }
    }

    /// Ce chemin est-il déjà en vol ou en refroidissement ?
    pub fn is_blocked(&self, path: &str, now: std::time::Instant) -> bool {
        self.in_flight.contains_key(path)
            || self.cooldown_until.get(path)
                .is_some_and(|until| *until > now)
    }

    /// Réserve un slot pour ce chemin et rend sa
    /// génération, ou `None` si bloqué / budget épuisé.
    pub fn begin(
        &mut self,
        path: &str,
        now: std::time::Instant,
    ) -> Option<u64> {
        if self.budget() == 0 || self.is_blocked(path, now) {
            return None;
        }
        self.next_generation += 1;
        let generation = self.next_generation;
        self.in_flight
            .insert(path.to_string(), (generation, now));
        Some(generation)
    }

    /// Annule une réservation dont le thread n'a pas pu
    /// démarrer : slot libéré sans zombie ni
    /// refroidissement (rien n'a été tenté).
    pub fn cancel(&mut self, path: &str, generation: u64) {
        if self.in_flight.get(path)
            .is_some_and(|(g, _)| *g == generation)
        {
            self.in_flight.remove(path);
        }
    }

    /// Un contrôle est revenu : tranche frais / zombie /
    /// inconnu par génération, libère ce qui doit l'être.
    pub fn finish(
        &mut self,
        path: &str,
        generation: u64,
    ) -> NetworkRecheckOutcome {
        if self.in_flight.get(path)
            .is_some_and(|(g, _)| *g == generation)
        {
            self.in_flight.remove(path);
            NetworkRecheckOutcome::Fresh
        } else if self.zombies
            .remove(&(path.to_string(), generation)).is_some()
        {
            NetworkRecheckOutcome::Zombie
        } else {
            NetworkRecheckOutcome::Unknown
        }
    }

    pub fn in_flight_len(&self) -> usize {
        self.in_flight.len()
    }

    pub fn zombie_len(&self) -> usize {
        self.zombies.len()
    }
}

/// Entrée de playlist non lisible en l'état : média local
/// absent, ou liste imbriquée absente gardée grisée comme
/// repère (voir `expand_playlist_file`). Une liste même
/// restaurée ne se joue jamais telle quelle — libmpv la
/// déplierait en désynchronisant le miroir — elle reste
/// grisée et retirable ; la réimporter la déplie pour de
/// vrai. Une adresse réseau reste toujours lisible ici.
pub fn is_unplayable_local(
    path: &str,
    exists: impl Fn(&str) -> bool,
) -> bool {
    if is_stream_url(path) {
        return false;
    }
    is_playlist_path(std::path::Path::new(path)) || !exists(path)
}

/// Plan de revérification des entrées grisées : budgets
/// séparés local/réseau et curseurs tournants, pour qu'une
/// playlist de plus de 100 absents soit entièrement
/// revérifiée en plusieurs affichages au lieu de toujours
/// re-contrôler les 100 premiers. Les chemins réseau
/// (UNC ou lettre mappée, classés par l'appelant via
/// `is_network_path`) partent en arrière-plan (budget
/// petit), jamais sur le thread interface. Logique pure :
/// `entries` = (grisée, chemin, réseau).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MissingRecheckPlan {
    pub local: Vec<usize>,
    pub network: Vec<usize>,
    pub next_local_cursor: usize,
    pub next_network_cursor: usize,
}

pub fn plan_missing_recheck(
    entries: &[(bool, &str, bool)],
    local_cursor: usize,
    network_cursor: usize,
    local_budget: usize,
    network_budget: usize,
) -> MissingRecheckPlan {
    let n = entries.len();
    let mut plan = MissingRecheckPlan {
        next_local_cursor: if n == 0 { 0 } else { local_cursor % n },
        next_network_cursor: if n == 0 { 0 } else { network_cursor % n },
        ..Default::default()
    };
    if n == 0 {
        return plan;
    }
    // Balayage en anneau depuis chaque curseur : on collecte
    // dans l'ordre de la playlist à partir du curseur, et le
    // curseur suivant repart juste après le dernier collecté
    // de sa catégorie — aucun absent n'est affamé.
    for step in 0..n {
        if plan.local.len() >= local_budget {
            break;
        }
        let i = (local_cursor + step) % n;
        let (missing, path, network) = entries[i];
        if missing && !network && !is_stream_url(path)
            && !is_playlist_path(std::path::Path::new(path))
        {
            plan.local.push(i);
            plan.next_local_cursor = (i + 1) % n;
        }
    }
    for step in 0..n {
        if plan.network.len() >= network_budget {
            break;
        }
        let i = (network_cursor + step) % n;
        let (missing, path, network) = entries[i];
        if missing && network
            && !is_playlist_path(std::path::Path::new(path))
        {
            plan.network.push(i);
            plan.next_network_cursor = (i + 1) % n;
        }
    }
    plan
}

/// Un chemin local semble être un média (extension connue).
/// Sans extension ou extension inconnue : écarté, pour ne pas
/// mettre un .txt ou un dossier dans la playlist par accident.
pub fn is_media_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| MEDIA_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Listes de lecture locales ouvrables : celles que Pandia
/// enregistre (`.m3u`) et celles qu'il s'enregistre pour
/// ouvrir sous Windows (`.m3u`, `.m3u8`, `.pls`, voir
/// install.rs). Une adresse réseau `.m3u8` reste un flux
/// HLS lu par libmpv, jamais une liste à déplier ici.
pub const PLAYLIST_EXTENSIONS: &[&str] = &["m3u", "m3u8", "pls"];

pub fn is_playlist_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| PLAYLIST_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Bornes de dépliage d'une liste : taille du fichier,
/// profondeur d'imbrication (une liste dans une liste) et
/// nombre d'entrées collectées. Au-delà, les entrées sont
/// comptées ignorées, jamais lues sans fin ni en silence.
pub const MAX_PLAYLIST_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_PLAYLIST_DEPTH: usize = 3;
const MAX_PLAYLIST_COLLECTED: usize = 5000;

/// Entrées d'une liste, dans l'ordre du fichier, titre et
/// durée annoncés compris. M3U/M3U8 : `#EXTINF:<durée>
/// [attributs],<titre>` s'applique à l'entrée suivante
/// (le titre peut contenir des virgules ; une virgule
/// entre guillemets d'attribut ne le commence pas), les
/// autres `#…` sont ignorés sans perdre l'EXTINF en
/// attente, un second EXTINF remplace le premier.
/// En-têtes HTTP d'une chaîne, trois formes relues :
/// `#EXTVLCOPT`, `#KODIPROP` et suffixe d'adresse
/// `|User-Agent=…&Referer=…` (voir
/// `split_url_header_suffix`). Priorité : le suffixe,
/// collé à l'adresse et lu en dernier, gagne champ par
/// champ sur les directives ; entre directives, la
/// dernière valeur valide gagne, comme avant. Une
/// valeur invalide, d'où qu'elle vienne, n'efface
/// jamais une valeur valide déjà annoncée.
/// PLS : `FileN=…` trié par N croissant, titre `TitleN`
/// et durée `LengthN` du même N (premier gagnant si la
/// clé est répétée), autres clés ignorées.
pub fn parse_playlist_entries(content: &str, is_pls: bool) -> Vec<LaunchItem> {
    if is_pls {
        return parse_pls_entries(content);
    }
    let mut entries = Vec::new();
    let mut pending: Option<(Option<String>, Option<f64>, Option<String>, Option<String>)> = None;
    let mut current_group: Option<String> = None;
    // En-têtes HTTP de la prochaine entrée seulement :
    // remis à zéro à chaque adresse consommée, jamais
    // hérités par la chaîne suivante (contrairement au
    // groupe `#EXTGRP`, qui persiste par convention).
    let mut pending_headers = HttpHeaders::default();
    for line in content.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // EXTINF avant le retrait des guillemets d'entrée :
        // un titre qui finit par un guillemet le garde.
        if let Some(extinf) = strip_extinf(line) {
            pending = Some(parse_extinf(extinf));
            continue;
        }
        if let Some(group) = strip_extgrp(line) {
            current_group = sanitize_playlist_title(group);
            continue;
        }
        // Directives d'en-têtes, avant ou après l'EXTINF
        // de l'entrée (les deux ordres existent dans les
        // listes réelles) : elles visent la prochaine
        // adresse, champ par champ, la dernière valeur
        // valide gagne.
        if let Some(rest) = strip_directive(line, "#EXTVLCOPT:") {
            parse_extvlcopt(rest, &mut pending_headers);
            continue;
        }
        if let Some(rest) = strip_directive(line, "#KODIPROP:") {
            parse_kodiprop(rest, &mut pending_headers);
            continue;
        }
        let line = line.trim_matches('"').trim();
        if line.starts_with('#') {
            continue;
        }
        let (title, duration_secs, group, logo) =
            pending.take().unwrap_or((None, None, None, None));
        // Suffixe d'en-têtes éventuel, appliqué après
        // les directives (prioritaire champ par champ)
        // et retiré de l'adresse gardée et jouée.
        let mut headers = std::mem::take(&mut pending_headers);
        let path = split_url_header_suffix(line, &mut headers);
        entries.push(LaunchItem {
            path: path.to_string(), title, duration_secs,
            group: group.or_else(|| current_group.clone()),
            source: None,
            logo,
            headers,
            missing: false,
        });
    }
    entries
}

/// Le reste d'une ligne directive `#NOM:…` (casse
/// ignorée), `None` pour toute autre ligne.
fn strip_directive<'a>(line: &'a str, prefix: &str) -> Option<&'a str> {
    let (head, rest) = line.split_at_checked(prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then_some(rest)
}

/// Valeur de directive éventuellement entre guillemets
/// englobants (retirés une fois).
fn unquote_directive_value(value: &str) -> &str {
    let value = value.trim();
    value.strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(value)
        .trim()
}

/// `#EXTVLCOPT:http-user-agent=…` /
/// `http-referrer=…` (alias `http-referer=` repris) :
/// seuls ces deux en-têtes sont repris, toute autre
/// option VLC (`http-proxy`, `network-caching`…) est
/// ignorée — jamais d'option arbitraire d'une liste
/// vers libmpv. Une valeur invalide n'efface pas une
/// valeur valide déjà annoncée pour la même entrée.
fn parse_extvlcopt(rest: &str, headers: &mut HttpHeaders) {
    let Some((key, value)) = rest.split_once('=') else { return };
    let value = unquote_directive_value(value);
    match key.trim().to_ascii_lowercase().as_str() {
        "http-user-agent" => {
            if let Some(ua) = sanitize_user_agent(value) {
                headers.user_agent = Some(ua);
            }
        }
        "http-referrer" | "http-referer" => {
            if let Some(referrer) = sanitize_referrer(value) {
                headers.referrer = Some(referrer);
            }
        }
        _ => {}
    }
}

/// `#KODIPROP:inputstream.adaptive.stream_headers=
/// User-Agent=…&Referer=…` : paires `Nom=valeur`
/// séparées par `&`, valeurs pourcentage-décodées
/// (`%20`… ; un `+` reste littéral, fréquent dans un
/// agent utilisateur). Seuls `User-Agent` et
/// `Referer`/`Referrer` sont repris ; `Cookie`,
/// `Authorization` et tout autre en-tête sont ignorés
/// sans être stockés ni journalisés. Les autres clés
/// KODIPROP (licence DRM, manifest…) sont hors
/// périmètre et ignorées de même.
fn parse_kodiprop(rest: &str, headers: &mut HttpHeaders) {
    let Some((key, value)) = rest.split_once('=') else { return };
    if !key.trim()
        .eq_ignore_ascii_case("inputstream.adaptive.stream_headers")
    {
        return;
    }
    for pair in value.split('&') {
        let Some((name, raw)) = pair.split_once('=') else { continue };
        apply_header_pair(name, raw, headers);
    }
}

/// Une paire `Nom=valeur` d'en-têtes annoncés
/// (`#KODIPROP` ou suffixe d'adresse) : casse libre,
/// valeur pourcentage-décodée (`%20`… ; un `+` reste
/// littéral, fréquent dans un agent utilisateur),
/// assainissement existant réutilisé tel quel. Seuls
/// `User-Agent` et `Referer`/`Referrer` sont repris ;
/// `Cookie`, `Authorization` et tout autre nom sont
/// ignorés sans même être décodés. Une valeur invalide
/// n'efface pas une valeur valide déjà annoncée.
fn apply_header_pair(name: &str, raw: &str, headers: &mut HttpHeaders) {
    match name.trim().to_ascii_lowercase().as_str() {
        "user-agent" => {
            let decoded = percent_decode(unquote_directive_value(raw));
            if let Some(ua) = sanitize_user_agent(&decoded) {
                headers.user_agent = Some(ua);
            }
        }
        "referer" | "referrer" => {
            let decoded = percent_decode(unquote_directive_value(raw));
            if let Some(referrer) = sanitize_referrer(&decoded) {
                headers.referrer = Some(referrer);
            }
        }
        _ => {}
    }
}

/// Forme suffixée des listes IPTV :
/// `https://…/chaine.m3u8|User-Agent=…&Referer=…`.
/// Si l'adresse de flux porte un tel suffixe reconnu,
/// ses en-têtes sont appliqués à `headers` (après les
/// directives, donc prioritaires champ par champ) et
/// l'adresse rendue est l'adresse sans suffixe : c'est
/// elle qui est gardée, affichée, exportée et jouée,
/// le suffixe ne part jamais tel quel vers libmpv.
///
/// Reconnu veut dire : après un `|`, uniquement des
/// paires `Nom=valeur` séparées par `&` (nom d'en-tête
/// plausible, casse libre), dont au moins une clé
/// connue — `User-Agent`, `Referer`/`Referrer`, ou
/// `Cookie`/`Authorization`, repris pour être retirés
/// de l'adresse mais jamais stockés. Les autres clés
/// d'un suffixe reconnu sont ignorées de même, et le
/// suffixe entier est retiré. En revanche un `|` sans
/// clé reconnue (`film|partie.m3u8`, `|X-Custom=foo`)
/// ou un suffixe mal formé (`|User-Agent=X&sans-egal`)
/// laisse l'adresse intacte en entier, sans en-tête
/// repris à moitié : on ne casse pas une adresse qui
/// n'annonçait pas d'en-têtes. Un `|` dans le chemin
/// avant le vrai suffixe est écarté de même, le
/// candidat suivant est essayé. Chemins locaux et
/// schémas hors flux ne sont jamais touchés ; pour un
/// flux non http (rtsp…), le suffixe est retiré de
/// l'adresse jouée et les en-têtes restent écartés
/// plus loin, comme ceux des directives.
fn split_url_header_suffix<'a>(
    line: &'a str,
    headers: &mut HttpHeaders,
) -> &'a str {
    for (pos, _) in line.match_indices('|') {
        let (base, suffix) = (&line[..pos], &line[pos + 1..]);
        if !is_stream_url(base) {
            continue;
        }
        let Some(pairs) = url_header_suffix_pairs(suffix) else {
            continue;
        };
        for (name, raw) in pairs {
            apply_header_pair(name, raw, headers);
        }
        return base;
    }
    line
}

/// Paires d'un suffixe d'en-têtes candidat, `None` si
/// ce n'en est pas un : paire sans `=`, nom
/// implausible ou aucune clé reconnue. Validation
/// complète avant tout effet, pour ne jamais appliquer
/// la moitié d'un suffixe mal formé ni retirer un bout
/// d'adresse ordinaire. Un `&` terminal ou doublé est
/// toléré (paire vide).
fn url_header_suffix_pairs(
    suffix: &str,
) -> Option<Vec<(&str, &str)>> {
    let mut pairs = Vec::new();
    let mut recognized = false;
    for pair in suffix.split('&') {
        if pair.trim().is_empty() {
            continue;
        }
        let (name, raw) = pair.split_once('=')?;
        let name = name.trim();
        if name.is_empty()
            || !name.chars().all(|c| {
                c.is_ascii_alphanumeric() || matches!(c, '-' | '_')
            })
        {
            return None;
        }
        recognized |= matches!(
            name.to_ascii_lowercase().as_str(),
            "user-agent" | "referer" | "referrer"
                | "cookie" | "authorization");
        pairs.push((name, raw));
    }
    recognized.then_some(pairs)
}

/// Le reste d'une ligne `#EXTINF:…` (casse ignorée, la
/// convention est en majuscules mais des outils écrivent
/// en minuscules), `None` pour toute autre ligne.
fn strip_extinf(line: &str) -> Option<&str> {
    let (head, rest) = line.split_at_checked(8)?;
    (head.eq_ignore_ascii_case("#EXTINF:")).then_some(rest)
}

/// `<durée>[ attributs],<titre>` : la durée est le premier
/// mot, le titre commence à la première virgule hors
/// guillemets (les attributs `tvg-id="…"` peuvent en
/// contenir) et garde ses propres virgules.
fn strip_extgrp(line: &str) -> Option<&str> {
    let (head, rest) = line.split_at_checked(8)?;
    (head.eq_ignore_ascii_case("#EXTGRP:")).then_some(rest)
}

fn parse_extinf(rest: &str) -> (Option<String>, Option<f64>, Option<String>, Option<String>) {
    let rest = rest.trim_start();
    let duration_token = rest.split(|c: char| c == ',' || c.is_whitespace())
        .next().unwrap_or("");
    let duration = playlist_duration(duration_token);
    let mut in_quotes = false;
    let mut escaped = false;
    let mut title = None;
    for (index, c) in rest.char_indices() {
        // Guillemet échappé dans un attribut
        // (`tvg-name="a \"b, c\""`) : il ne ferme pas
        // l'attribut, la virgule suivante reste dedans.
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            ',' if !in_quotes => {
                title = sanitize_playlist_title(&rest[index + 1..]);
                break;
            }
            _ => {}
        }
    }
    (title, duration, extinf_group(rest), extinf_logo(rest))
}

/// Attribut IPTV `group-title="..."` (guillemets ou valeur
/// nue), cherché seulement avant le titre. La valeur est
/// assainie comme un titre : aucun contrôle, aucun
/// identifiant d'adresse, longueur bornée.
fn extinf_group(rest: &str) -> Option<String> {
    extinf_attribute(rest, "group-title")
        .and_then(|v| sanitize_playlist_title(&v))
}

/// Logo IPTV `tvg-logo="..."`, cherché seulement avant
/// le titre et assaini comme une adresse d'image
/// http/https sans identifiants. Pandia ne le télécharge
/// jamais (aucune requête surprise vers la source) : il
/// sert de marqueur pour la pastille d'initiales et il
/// est réexporté dans la liste de l'utilisateur.
fn extinf_logo(rest: &str) -> Option<String> {
    extinf_attribute(rest, "tvg-logo")
        .and_then(|v| sanitize_logo_url(&v))
}

/// Adresse de logo assainie : http/https seulement,
/// bornée, aucun blanc/contrôle/guillemet, aucun
/// identifiant dans l'autorité, fragment retiré.
pub fn sanitize_logo_url(raw: &str) -> Option<String> {
    let value = raw.trim();
    if value.chars().count() > MAX_REFERRER_CHARS
        || value.contains('"')
        || !is_browser_url(value)
    {
        return None;
    }
    let (_, rest) = value.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.contains('@') {
        return None;
    }
    Some(value.split('#').next().unwrap_or(value).to_string())
}

/// Initiales de pastille logo : première lettre ou
/// chiffre des deux premiers mots du titre, majuscules
/// (« Chaîne A » = CA, « TF1 » = TF), jamais inventées
/// au-delà du titre réel.
pub fn logo_initials(title: &str) -> String {
    let words: Vec<&str> = title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    let initials: String = match words.as_slice() {
        [] => String::new(),
        [only] => only.chars().take(2)
            .flat_map(|c| c.to_uppercase()).collect(),
        [first, second, ..] => [first, second].iter()
            .filter_map(|w| w.chars().next())
            .flat_map(|c| c.to_uppercase()).collect(),
    };
    // Plafond d'affichage : une majuscule Unicode peut
    // s'étendre (ß = SS), la pastille ne porte jamais
    // plus de deux caractères.
    initials.chars().take(2).collect()
}

/// Monogramme de chaîne playlist : toute entrée flux
/// (chaîne IPTV de la liste de l'utilisateur, logo
/// annoncé ou non) porte sa pastille d'initiales, pour
/// un repère visuel cohérent d'une ligne à l'autre.
/// Un fichier local n'en porte jamais : son affichage
/// historique façon IINA reste inchangé. Aucune image
/// distante n'est téléchargée.
pub fn channel_monogram(title: &str, is_stream: bool) -> String {
    if is_stream { logo_initials(title) } else { String::new() }
}

fn extinf_attribute(rest: &str, name: &str) -> Option<String> {
    // Attributs seulement, avant la virgule du titre hors
    // guillemets : un titre contenant group-title= ne crée
    // pas un faux groupe.
    let mut in_quotes=false; let mut escaped=false; let mut attrs=rest;
    for (i,c) in rest.char_indices() {
        if escaped { escaped=false; continue; }
        match c {
            '\\' if in_quotes => escaped=true,
            '"' => in_quotes=!in_quotes,
            ',' if !in_quotes => { attrs=&rest[..i]; break; }
            _ => {}
        }
    }
    let lower=attrs.to_ascii_lowercase();
    let pos=lower.find(name)?;
    let after=attrs[pos+name.len()..].trim_start();
    let after=after.strip_prefix('=')?.trim_start();
    let value=if let Some(quoted)=after.strip_prefix('"') {
        let mut out=String::new(); let mut esc=false;
        for c in quoted.chars() {
            if esc { out.push(c); esc=false; }
            else if c=='\\' { esc=true; }
            else if c=='"' { break; }
            else { out.push(c); }
        } out
    } else { after.split([',',' ','\t']).next().unwrap_or("").to_string() };
    Some(value)
}

fn parse_pls_entries(content: &str) -> Vec<LaunchItem> {
    use std::collections::HashMap;
    let mut files: Vec<(u64, usize, String)> = Vec::new();
    let mut titles: HashMap<u64, String> = HashMap::new();
    let mut lengths: HashMap<u64, f64> = HashMap::new();
    for (index, line) in content.lines().enumerate() {
        let Some((key, value)) = line.split_once('=') else { continue };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim().trim_matches('"').trim();
        if value.is_empty() {
            continue;
        }
        let numbered = |prefix: &str| key.strip_prefix(prefix)
            .and_then(|n| n.parse::<u64>().ok());
        if let Some(number) = numbered("file") {
            files.push((number, index, value.to_string()));
        } else if let Some(number) = numbered("title") {
            // Premier TitleN gagnant, comme la première
            // occurrence d'un doublon de fichier.
            if let Some(title) = sanitize_playlist_title(value) {
                titles.entry(number).or_insert(title);
            }
        } else if let Some(number) = numbered("length") {
            if let Some(duration) = playlist_duration(value) {
                lengths.entry(number).or_insert(duration);
            }
        }
    }
    files.sort_by_key(|(number, index, _)| (*number, *index));
    files.into_iter().map(|(number, _, path)| LaunchItem {
        title: titles.get(&number).cloned(),
        duration_secs: lengths.get(&number).copied(),
        group: None,
        source: None,
        logo: None,
        headers: HttpHeaders::default(),
        missing: false,
        path,
    }).collect()
}

/// Décode le contenu d'une liste : UTF-8 (BOM ou non),
/// UTF-16 avec BOM (listes exportées par d'anciens lecteurs
/// Windows), sinon Windows-1252 — le `.m3u` historique,
/// dont les accents français ne sont pas de l'UTF-8 valide
/// et deviendraient des chemins introuvables en perteux.
fn decode_playlist_bytes(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    for (bom, little_endian) in [([0xFF, 0xFE], true), ([0xFE, 0xFF], false)] {
        if let Some(rest) = bytes.strip_prefix(&bom) {
            let units: Vec<u16> = rest.chunks_exact(2)
                .map(|pair| if little_endian {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                })
                .collect();
            return String::from_utf16_lossy(&units);
        }
    }
    // UTF-16 sans BOM (exports anciens) : des octets nuls
    // sur presque tous les octets de poids fort d'un côté
    // seulement — impossible dans un .m3u Windows-1252.
    if bytes.len() >= 4 {
        let pairs = bytes.chunks_exact(2).take(256);
        let (mut total, mut zero_high_le, mut zero_high_be) = (0usize, 0usize, 0usize);
        for pair in pairs {
            total += 1;
            if pair[1] == 0 && pair[0] != 0 { zero_high_le += 1; }
            if pair[0] == 0 && pair[1] != 0 { zero_high_be += 1; }
        }
        let little_endian = if zero_high_le * 10 >= total * 9 {
            Some(true)
        } else if zero_high_be * 10 >= total * 9 {
            Some(false)
        } else {
            None
        };
        if let Some(little_endian) = little_endian {
            let units: Vec<u16> = bytes.chunks_exact(2)
                .map(|pair| if little_endian {
                    u16::from_le_bytes([pair[0], pair[1]])
                } else {
                    u16::from_be_bytes([pair[0], pair[1]])
                })
                .collect();
            return String::from_utf16_lossy(&units);
        }
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => bytes.iter().map(|&byte| windows_1252_char(byte)).collect(),
    }
}

/// Windows-1252 : ASCII et Latin-1 tels quels, plage
/// 0x80–0x9F selon la table Microsoft (les cinq octets non
/// définis gardent leur point de code, convention WHATWG).
fn windows_1252_char(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡',
        'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8D}', 'Ž', '\u{8F}',
        '\u{90}', '‘', '’', '“', '”', '•', '–', '—',
        '˜', '™', 'š', '›', 'œ', '\u{9D}', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9F => HIGH[(byte - 0x80) as usize],
        _ => byte as char,
    }
}

/// Pourcentage-décode une URI `file://` (octets UTF-8) ;
/// un `%` non suivi de deux chiffres hexadécimaux reste
/// littéral plutôt que de faire échouer toute l'entrée.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let decoded = if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
            match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                (Some(hi), Some(lo)) => Some(hi * 16 + lo),
                _ => None,
            }
        } else {
            None
        };
        match decoded {
            Some(byte) => { out.push(byte); i += 3; }
            None => { out.push(bytes[i]); i += 1; }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Résout une entrée de liste : adresse de flux telle
/// quelle, URI `file://` convertie en chemin, chemin
/// absolu tel quel, chemin relatif joint au dossier de la
/// liste (jamais au dossier courant, qui peut différer).
/// Tout autre schéma (`ftp://`, `javascript:`…) est refusé.
/// Résout une entrée tapée/collée/d'une liste : adresse de
/// flux telle quelle, `file://` décodé (UNC compris),
/// relatif joint au dossier de base, schéma étranger
/// refusé. Partagée listes, champ adresse et collage.
pub fn resolve_playlist_entry(entry: &str, base_dir: &std::path::Path) -> Option<String> {
    let entry = entry.trim();
    if entry.is_empty() {
        return None;
    }
    if is_stream_url(entry) {
        return Some(entry.to_string());
    }
    let lower = entry.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("file://") {
        let rest = &entry[entry.len() - rest.len()..];
        // `file://serveur/partage/…` : hôte réseau, chemin
        // UNC Windows ; `file:///…`, `file://localhost/…`,
        // et les formes non standard `file://C:/…` /
        // `file://./…` produites par d'anciens outils sont
        // locaux, jamais des UNC.
        let host = rest.split('/').next().unwrap_or("");
        let local_host = host == "."
            || (host.len() == 2 && host.as_bytes()[1] == b':'
                && host.as_bytes()[0].is_ascii_alphabetic());
        if local_host {
            let path = percent_decode(rest);
            return if path.is_empty() { None } else { Some(path) };
        }
        if !rest.starts_with('/') && !rest.to_ascii_lowercase().starts_with("localhost/") {
            let unc = percent_decode(rest).replace('/', "\\");
            return Some(format!("\\\\{unc}"));
        }
        let local = if rest.to_ascii_lowercase().starts_with("localhost/") {
            &rest["localhost".len()..]
        } else {
            rest
        };
        let path = percent_decode(local);
        // `file:///C:/films` : le slash avant la lettre de
        // lecteur n'appartient pas au chemin Windows.
        let bytes = path.as_bytes();
        let path = if bytes.len() >= 3 && bytes[0] == b'/'
            && bytes[1].is_ascii_alphabetic() && bytes[2] == b':' {
            path[1..].to_string()
        } else {
            path
        };
        return if path.is_empty() { None } else { Some(path) };
    }
    // Schéma étranger : `mot:` (avec ou sans `//`) hors
    // lettre de lecteur Windows seule (`C:\…`, `C:/…`).
    // Un chemin relatif ne contient pas de `:` avant son
    // premier séparateur sous Windows.
    let has_scheme = entry.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && scheme.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    });
    if has_scheme {
        return None;
    }
    // `C:ep1.mkv` : relatif au dossier courant du lecteur
    // C: sous Windows, inconnu ici. Le dossier de la liste
    // est la seule résolution sensée si c'est le même
    // lecteur ; sinon l'entrée reste telle quelle et le
    // test d'existence tranchera.
    let bytes = entry.as_bytes();
    if bytes.len() > 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic()
        && bytes[2] != b'/' && bytes[2] != b'\\'
    {
        let base = base_dir.to_string_lossy();
        let base_bytes = base.as_bytes();
        if base_bytes.len() >= 2 && base_bytes[1] == b':'
            && base_bytes[0].eq_ignore_ascii_case(&bytes[0])
        {
            return Some(base_dir.join(&entry[2..])
                .to_string_lossy().into_owned());
        }
        return Some(entry.to_string());
    }
    let path = std::path::Path::new(entry);
    if path.is_absolute()
        || (entry.len() >= 2 && entry.as_bytes()[1] == b':'
            && entry.as_bytes()[0].is_ascii_alphabetic())
        || entry.starts_with("\\\\")
    {
        Some(entry.to_string())
    } else {
        Some(base_dir.join(path).to_string_lossy().into_owned())
    }
}

/// Déplie les listes locales d'une sélection (lancement,
/// dépôt, dialogue Ouvrir) en leurs médias, à leur place
/// dans l'ordre ; les autres éléments passent tels quels
/// (leur filtrage reste celui de l'appelant et de
/// `launch_items`, comme avant ce dépliage).
/// Entrées écartées — non-média, schéma refusé, liste
/// illisible/trop grosse, cycle ou imbrication trop
/// profonde, surplus — comptées dans le second élément,
/// jamais silencieuses. Un média local absent n'est pas
/// écarté : il sort marqué `missing`, grisé façon IINA. `exists` est
/// injecté comme dans la validation de lancement. Le tri
/// final (doublons, borne 500) reste `launch_items`.
pub fn expand_playlist_items(
    items: Vec<LaunchItem>,
    exists: impl Fn(&str) -> bool,
) -> (Vec<LaunchItem>, usize) {
    let mut out: Vec<LaunchItem> = Vec::new();
    let mut ignored = 0usize;
    let mut visited: HashSet<String> = HashSet::new();
    for item in items {
        if !is_stream_url(&item.path)
            && is_playlist_path(std::path::Path::new(&item.path))
        {
            // Le titre éventuel d'une liste imbriquée ne
            // s'applique pas à ses médias : chacun garde
            // le sien, annoncé dans la liste elle-même.
            expand_playlist_file(
                item.clone(), 0, &exists, &mut visited, &mut out, &mut ignored);
        } else if out.len() < MAX_PLAYLIST_COLLECTED {
            out.push(item);
        } else {
            ignored += 1;
        }
    }
    (out, ignored)
}

fn expand_playlist_file(
    item: LaunchItem,
    depth: usize,
    exists: &impl Fn(&str) -> bool,
    visited: &mut HashSet<String>,
    out: &mut Vec<LaunchItem>,
    ignored: &mut usize,
) {
    // Cycle (liste qui se contient, directement ou non) :
    // chaque liste ne se déplie qu'une fois par sélection.
    // Clé canonique : `sous/../liste.m3u` et `liste.m3u`
    // désignent le même fichier malgré des chaînes
    // différentes ; repli sur la clé de doublon si le
    // fichier a disparu entre-temps.
    let path = item.path.as_str();
    let visit_key = std::fs::canonicalize(path)
        .map(|canonical| dedup_key(&canonical.to_string_lossy()))
        .unwrap_or_else(|_| dedup_key(path));
    if depth > MAX_PLAYLIST_DEPTH || !visited.insert(visit_key) {
        *ignored += 1;
        return;
    }
    let file = std::path::Path::new(path);
    let meta = std::fs::metadata(file).ok();
    let content = meta.as_ref()
        .filter(|meta| meta.is_file() && meta.len() <= MAX_PLAYLIST_BYTES)
        .and_then(|_| std::fs::read(file).ok());
    let Some(content) = content else {
        // Liste imbriquée absente : repère grisé à sa place,
        // titre/durée annoncés gardés, retirable — jamais
        // comptée ignorée en silence. Présente mais illisible
        // ou trop grosse : comptée ignorée, pas « absente ».
        if meta.is_none() {
            push_collected(
                LaunchItem {
                    missing: true,
                    headers: HttpHeaders::default(),
                    ..item
                }, out, ignored);
        } else {
            *ignored += 1;
        }
        return;
    };
    let is_pls = file.extension().and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pls"));
    let base_dir = file.parent().unwrap_or_else(|| std::path::Path::new(""));
    // Source nommée : le nom du fichier de liste de
    // l'utilisateur, assaini comme un titre. Posée sur
    // les flux seulement (IPTV) : une liste de films
    // locaux garde l'affichage historique sans en-tête.
    let source_name = file.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .and_then(|s| sanitize_playlist_title(&s));
    for entry in parse_playlist_entries(&decode_playlist_bytes(&content), is_pls) {
        let Some(resolved) = resolve_playlist_entry(&entry.path, base_dir) else {
            *ignored += 1;
            continue;
        };
        if is_stream_url(&resolved) {
            // En-têtes seulement pour http/https : un flux
            // rtsp/rtmp ne reçoit ni agent ni référent.
            let headers = if is_http_url(&resolved) {
                entry.headers.sanitized()
            } else {
                HttpHeaders::default()
            };
            push_collected(
                LaunchItem {
                    path: resolved, headers,
                    source: source_name.clone(),
                    ..entry
                },
                out, ignored);
        } else if is_playlist_path(std::path::Path::new(&resolved)) {
            // Les en-têtes annoncés pour une liste imbriquée
            // ne descendent jamais vers ses chaînes : chacune
            // porte les siens, annoncés dans la liste même.
            expand_playlist_file(
                LaunchItem {
                    path: resolved,
                    headers: HttpHeaders::default(),
                    ..entry
                },
                depth + 1, exists, visited, out, ignored);
        } else if is_media_path(std::path::Path::new(&resolved)) {
            // Média absent façon IINA : l'entrée reste
            // dans la liste, marquée absente (grisée,
            // non lisible, retirable), titre et durée
            // annoncés gardés. Seuls les non-médias et
            // schémas refusés restent comptés ignorés.
            let missing = !exists(&resolved);
            push_collected(
                LaunchItem {
                    path: resolved, missing,
                    headers: HttpHeaders::default(),
                    ..entry
                },
                out, ignored);
        } else {
            *ignored += 1;
        }
    }
}

fn push_collected(item: LaunchItem, out: &mut Vec<LaunchItem>, ignored: &mut usize) {
    if out.len() < MAX_PLAYLIST_COLLECTED {
        out.push(item);
    } else {
        *ignored += 1;
    }
}

/// Trie les arguments de lancement : garde, dans l'ordre, les
/// médias locaux et les adresses réseau ; écarte les options
/// (`-…`), les vides et les doublons (première occurrence
/// gagne, titre et durée compris, comparaison insensible
/// à la casse façon Windows).
/// Ne touche pas au disque : l'existence est vérifiée par
/// l'appelant pour les chemins locaux.
pub fn launch_items(
    args: impl IntoIterator<Item = LaunchItem>,
) -> Vec<LaunchItem> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<LaunchItem> = Vec::new();
    for arg in args {
        if out.len() >= MAX_LAUNCH_ITEMS {
            break;
        }
        let item = arg.path.trim().trim_matches('"').trim().to_string();
        // Option seulement si ce n'est pas un média : un
        // fichier nommé « -film.mkv » reste ouvrable.
        if item.is_empty()
            || (item.starts_with('-')
                && !is_media_path(std::path::Path::new(&item))
                && !is_stream_url(&item))
        {
            continue;
        }
        if !is_stream_url(&item) && !is_media_path(std::path::Path::new(&item))
            && !(arg.missing
                && is_playlist_path(std::path::Path::new(&item)))
        {
            continue;
        }
        let key = dedup_key(&item);
        if !seen.insert(key) {
            continue;
        }
        // Défense en profondeur : en-têtes réassainis, et
        // seulement pour un flux http/https.
        let headers = if is_http_url(&item) {
            arg.headers.sanitized()
        } else {
            HttpHeaders::default()
        };
        out.push(LaunchItem { path: item, headers, ..arg });
    }
    out
}

/// Clé de doublon unique, partagée lancement et file :
/// chemin local normalisé Windows (casse, / contre \),
/// URL exacte (un serveur peut distinguer /A.mkv et /a.mkv).
pub fn dedup_key(item: &str) -> String {
    if is_stream_url(item) {
        return item.to_string();
    }
    // Normalisation lexicale (sans toucher au disque, un
    // absent grisé doit aussi se dédoublonner) : casse
    // Windows, séparateurs, segments `.` et `..` résolus
    // — `dossier/./ep1.mkv` venu d'une liste et
    // `dossier/ep1.mkv` direct sont le même film, pas un
    // doublon en file. Préfixe UNC `//` gardé, `..` de
    // tête d'un chemin relatif gardé.
    let lower = item.to_lowercase().replace('\\', "/");
    let (prefix, rest) = if let Some(rest) = lower.strip_prefix("//") {
        ("//", rest)
    } else if lower.starts_with('/') {
        ("/", &lower[1..])
    } else {
        ("", lower.as_str())
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if parts.last().is_some_and(|last| *last != ".."
                    && !last.ends_with(':')) {
                    parts.pop();
                } else if prefix.is_empty() {
                    parts.push(part);
                }
            }
            _ => parts.push(part),
        }
    }
    format!("{prefix}{}", parts.join("/"))
}

/// Modales qui bloquent un dépôt de fichiers : déposer un
/// film pendant l'édition du rognage/delogo changeait le
/// média sous la session, puis Annuler/Échap réécrivait le
/// rognage de l'ancien film sur le nouveau. Même danger
/// sous confirmation de suppression, édition de texte
/// et adresse : le dépôt est refusé franchement, jamais
/// mis en file en silence. Les menus ouverts ne bloquent
/// pas (ils se ferment au dépôt), pas plus que les
/// fenêtres séparées non modales (À propos, Inspecteur,
/// Journal, Réglages, Historique).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ModalState {
    pub crop: bool,
    pub delogo: bool,
    pub delete: bool,
    pub text_edit: bool,
    pub url: bool,
}

impl ModalState {
    pub fn blocks_drop(&self) -> bool {
        self.crop || self.delogo || self.delete || self.text_edit
            || self.url
    }
}

/// Premier élément à jouer + reste à mettre en file, ou `None`
/// si rien d'ouvrable. Le premier gagne toujours : c'est celui
/// que l'utilisateur a désigné en premier.
pub fn split_first<T>(items: Vec<T>) -> Option<(T, Vec<T>)> {
    let mut iter = items.into_iter();
    let first = iter.next()?;
    Some((first, iter.collect()))
}

/// Titre d'affichage d'un élément de file : nom de fichier pour
/// un chemin, adresse telle quelle pour un flux.
pub fn queue_title(item: &str) -> String {
    if is_stream_url(item) {
        // Jamais d'identifiants affichés : on ne retire le
        // userinfo que dans l'autorité (avant le premier /),
        // un @ dans le chemin ou la query reste intact.
        if let Some((scheme, rest)) = item.split_once("://") {
            let (authority, tail) = match rest.find('/') {
                Some(i) => (&rest[..i], &rest[i..]),
                None => (rest, ""),
            };
            let host = authority.rsplit('@').next().unwrap_or(authority);
            return format!("{scheme}://{host}{tail}");
        }
        return item.to_string();
    }
    PathBuf::from(item)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| item.to_string())
}

/// Extensions de sous-titres externes acceptées en dépôt
/// (mêmes que le dialogue « Ajouter un fichier »).
pub const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub"];

/// Borne des sous-titres d'un même dépôt : au-delà, ce n'est
/// plus un geste d'utilisateur mais un dossier entier.
pub const MAX_DROP_SUBTITLES: usize = 20;

/// Fenêtre de regroupement d'un dépôt : winit livre un
/// événement par fichier déposé ; ceux qui arrivent dans
/// cette fenêtre forment UN dépôt façon IINA (premier joue,
/// reste en file), pas une suite de remplacements.
pub const DROP_BATCH_WINDOW_MS: u64 = 300;

/// Un chemin local semble être un sous-titre externe.
pub fn is_subtitle_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUBTITLE_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Plan d'un dépôt regroupé : médias à ouvrir (premier joue,
/// reste en file), sous-titres à ajouter au film, et nombre
/// d'éléments écartés (ni média ni sous-titre, doublons —
/// médias dédoublonnés par `launch_items`, sous-titres ici —
/// surplus au-delà des bornes ; minimum si le budget de
/// scan d'un dossier géant a interrompu le comptage).
#[derive(Debug, Default, PartialEq)]
pub struct DropPlan {
    pub media: Vec<LaunchItem>,
    pub subtitles: Vec<String>,
    pub ignored: usize,
}

pub fn classify_dropped(items: Vec<LaunchItem>) -> DropPlan {
    let total = items.len();
    let mut subtitle_candidates: Vec<String> = Vec::new();
    let mut media_candidates: Vec<LaunchItem> = Vec::new();
    for item in items {
        // Guillemets puis espaces à l'intérieur des
        // guillemets : nettoyer dans les deux sens.
        let clean = item.path.trim().trim_matches('"').trim()
            .trim_matches('"').trim().to_string();
        if is_subtitle_path(std::path::Path::new(&clean)) {
            subtitle_candidates.push(clean);
        } else {
            media_candidates.push(LaunchItem { path: clean, ..item });
        }
    }
    let media = launch_items(media_candidates);
    let mut seen: HashSet<String> = HashSet::new();
    let mut subtitles: Vec<String> = Vec::new();
    for sub in subtitle_candidates {
        if subtitles.len() >= MAX_DROP_SUBTITLES {
            break;
        }
        if seen.insert(dedup_key(&sub)) {
            subtitles.push(sub);
        }
    }
    let ignored = total.saturating_sub(media.len() + subtitles.len());
    DropPlan { media, subtitles, ignored }
}

/// Extensions audio seul (sous-ensemble de
/// [`MEDIA_EXTENSIONS`]) : un morceau de musique n'a pas
/// de sous-titres associés dans le menu playlist.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "ogg", "oga", "m4a", "wav", "opus", "aac", "wma",
];

pub fn is_audio_path(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| AUDIO_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Bornes du scan des sous-titres associés (menu
/// contextuel playlist, cahier §6) : entrées de dossier
/// lues au plus, associés affichés au plus. Le scan ne
/// tourne qu'à l'ouverture du menu, sur un dossier local
/// (jamais flux, UNC ni lettre réseau mappée : l'appelant
/// tranche avant), donc borné = jamais de gel d'interface
/// sur un dossier géant.
pub const MAX_ASSOCIATED_SCAN_ENTRIES: usize = 10_000;
pub const MAX_ASSOCIATED_SUBTITLES: usize = 50;

/// Suffixe de nom associé au film : langue (`fr`, `fra`,
/// `fr-FR`, `pt_BR`), marqueur usuel (`forced`, `sdh`,
/// `cc`, `default`, `full`, `signs`, `songs`) ou numéro,
/// enchaînés par `.`/`-`/`_`/espace (`film.en.forced`,
/// `film-fr-sdh`). Un suffixe libre (`film.trailer`,
/// `film.fanart`) n'associe pas : ce n'est pas un
/// sous-titre de ce film, même avec une extension de
/// sous-titre.
fn associated_suffix(suffix: &str) -> bool {
    let tokens: Vec<&str> = suffix
        .split(['.', '-', '_', ' '])
        .filter(|t| !t.is_empty())
        .collect();
    !tokens.is_empty()
        && tokens.iter().all(|t| {
            let lower = t.to_ascii_lowercase();
            (lower.len() >= 2
                && lower.len() <= 3
                && lower.chars().all(|c| c.is_ascii_alphabetic()))
                || matches!(
                    lower.as_str(),
                    "forced" | "sdh" | "cc" | "default" | "full"
                        | "signs" | "songs" | "vostfr" | "vost"
                        | "vf" | "french" | "francais" | "english"
                        | "anglais")
                || lower.chars().all(|c| c.is_ascii_digit())
        })
}

/// Ce nom de fichier est-il un sous-titre associé au film
/// `movie_file_name` ? Même radical exact (casse libre),
/// ou radical + séparateur + suffixe langue/marqueur,
/// extension de [`SUBTITLE_EXTENSIONS`]. Le radical
/// préfixe trompeur n'associe jamais : `film2.fr.srt` et
/// `filmfr.srt` ne sont pas les sous-titres de `film.mkv`.
pub fn is_associated_subtitle_name(
    movie_file_name: &str,
    candidate_file_name: &str,
) -> bool {
    let movie = std::path::Path::new(movie_file_name);
    let candidate = std::path::Path::new(candidate_file_name);
    if !is_subtitle_path(candidate) {
        return false;
    }
    let (Some(movie_stem), Some(candidate_stem)) =
        (movie.file_stem().and_then(|s| s.to_str()),
         candidate.file_stem().and_then(|s| s.to_str()))
    else {
        return false;
    };
    let movie_stem = movie_stem.to_lowercase();
    let candidate_stem = candidate_stem.to_lowercase();
    if candidate_stem == movie_stem {
        return true;
    }
    let Some(rest) = candidate_stem.strip_prefix(&movie_stem) else {
        return false;
    };
    let mut chars = rest.chars();
    matches!(chars.next(), Some('.' | '-' | '_' | ' '))
        && associated_suffix(chars.as_str())
}

/// Associés parmi des noms de fichiers (pur, testable) :
/// tri stable — radical exact d'abord, puis ordre
/// naturel insensible à la casse (épisode 2 avant 10) —
/// dédoublonnés casse libre, bornés à
/// [`MAX_ASSOCIATED_SUBTITLES`].
pub fn associated_subtitle_names(
    movie_file_name: &str,
    names: impl IntoIterator<Item = String>,
) -> Vec<String> {
    let movie_stem = std::path::Path::new(movie_file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<String> = Vec::new();
    for name in names {
        if !is_associated_subtitle_name(movie_file_name, &name) {
            continue;
        }
        let key = name.to_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push(name);
    }
    out.sort_by(|a, b| {
        let exact = |n: &str| {
            std::path::Path::new(n)
                .file_stem()
                .map(|s| s.to_string_lossy().to_lowercase())
                .is_some_and(|stem| stem == movie_stem)
        };
        exact(b)
            .cmp(&exact(a))
            .then_with(|| natural_cmp(a, b))
            .then_with(|| a.cmp(b))
    });
    out.truncate(MAX_ASSOCIATED_SUBTITLES);
    out
}

/// Scan borné du dossier du film (local seulement,
/// l'appelant a déjà écarté flux/réseau) : chemins
/// complets des associés, et `true` si le dossier
/// dépassait la borne de lecture (liste possiblement
/// incomplète, dit dans le menu plutôt que tu).
pub fn scan_associated_subtitles(
    movie_path: &std::path::Path,
) -> (Vec<String>, bool) {
    let (Some(dir), Some(file_name)) =
        (movie_path.parent(), movie_path.file_name())
    else {
        return (Vec::new(), false);
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (Vec::new(), false);
    };
    let mut names: Vec<String> = Vec::new();
    let mut truncated = false;
    for (read, entry) in entries.enumerate() {
        if read >= MAX_ASSOCIATED_SCAN_ENTRIES {
            truncated = true;
            break;
        }
        let Ok(entry) = entry else { continue };
        // Fichiers seulement : un dossier nommé
        // `film.fr.srt` n'est pas un sous-titre.
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    let movie_name = file_name.to_string_lossy();
    let associated = associated_subtitle_names(&movie_name, names)
        .into_iter()
        .map(|name| dir.join(&name).to_string_lossy().into_owned())
        .collect();
    (associated, truncated)
}

/// Bornes de l'ajout automatique du dossier façon IINA
/// (Réglages > Général > Liste de lecture, cahier §7) :
/// entrées de dossier lues au plus, médias gardés au
/// plus. Le scan ne tourne qu'à l'ouverture d'UN fichier
/// local (jamais flux, UNC ni lettre réseau mappée :
/// l'appelant tranche avant), donc borné = jamais de gel
/// d'interface sur un dossier géant.
pub const MAX_FOLDER_SCAN_ENTRIES: usize = 2_000;
pub const MAX_FOLDER_PLAYLIST_ITEMS: usize = MAX_LAUNCH_ITEMS;

/// Médias du même dossier que le fichier ouvert (pur,
/// testable) : même famille seulement (un film n'attire
/// pas les MP3 du dossier, un morceau n'attire pas les
/// films), ordre naturel insensible à la casse (épisode
/// 2 avant 10), dédoublonnés casse libre, fichiers
/// cachés (nom en `.`) écartés. Le fichier ouvert doit
/// être dans la liste : absent (course, scan incomplet),
/// la liste rendue est vide et l'appelant ouvre le
/// fichier seul comme avant, jamais une playlist sans
/// lui. Au-delà de la borne, fenêtre centrée sur le
/// fichier ouvert (autant d'avant que d'après) plutôt
/// que les 500 premiers : précédent/suivant restent
/// vrais des deux côtés.
pub fn folder_media_names(
    chosen_file_name: &str,
    names: impl IntoIterator<Item = String>,
) -> Vec<String> {
    let chosen = std::path::Path::new(chosen_file_name);
    if !is_media_path(chosen) {
        return Vec::new();
    }
    let chosen_audio = is_audio_path(chosen);
    // HashSet, jamais un Vec balayé : le dédoublonnage
    // d'un gros dossier ne doit pas coûter O(n²) sur le
    // thread interface (audit conseil).
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<String> = Vec::new();
    for name in names {
        if name.starts_with('.') {
            continue;
        }
        let candidate = std::path::Path::new(&name);
        if !is_media_path(candidate)
            || is_audio_path(candidate) != chosen_audio
        {
            continue;
        }
        if !seen.insert(name.to_lowercase()) {
            continue;
        }
        out.push(name);
    }
    out.sort_by(|a, b| {
        natural_cmp(a, b).then_with(|| a.cmp(b))
    });
    let Some(index) = out.iter().position(|name| {
        name.eq_ignore_ascii_case(chosen_file_name)
    }) else {
        return Vec::new();
    };
    if out.len() > MAX_FOLDER_PLAYLIST_ITEMS {
        let half = MAX_FOLDER_PLAYLIST_ITEMS / 2;
        let start = index
            .saturating_sub(half)
            .min(out.len() - MAX_FOLDER_PLAYLIST_ITEMS);
        out.drain(..start);
        out.truncate(MAX_FOLDER_PLAYLIST_ITEMS);
    }
    out
}

/// Scan borné du dossier du fichier ouvert (local
/// seulement, l'appelant a déjà écarté flux/réseau) :
/// chemins complets des médias de même famille dans
/// l'ordre naturel, fichier ouvert compris, et `true`
/// si le dossier dépassait la borne de lecture (liste
/// possiblement incomplète, dite par notice plutôt que
/// tue — audit conseil). Vide si le dossier est
/// illisible ou le fichier absent du scan : l'appelant
/// ouvre alors le fichier seul.
pub fn scan_same_folder_media(
    chosen_path: &std::path::Path,
) -> (Vec<String>, bool) {
    let (Some(dir), Some(file_name)) =
        (chosen_path.parent(), chosen_path.file_name())
    else {
        return (Vec::new(), false);
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return (Vec::new(), false);
    };
    let mut names: Vec<String> = Vec::new();
    let mut truncated = false;
    for (read, entry) in entries.enumerate() {
        if read >= MAX_FOLDER_SCAN_ENTRIES {
            truncated = true;
            break;
        }
        let Ok(entry) = entry else { continue };
        // Fichiers seulement : un dossier nommé
        // `ep2.mkv` n'est pas un épisode.
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    let chosen_name = file_name.to_string_lossy();
    let media = folder_media_names(&chosen_name, names)
        .into_iter()
        .map(|name| dir.join(&name).to_string_lossy().into_owned())
        .collect();
    (media, truncated)
}

/// Piste de sous-titre externe déjà chargée pour ce
/// fichier (comparaison Windows casse/séparateurs) :
/// redéposer le même sous-titre le resélectionne au lieu
/// d'empiler un doublon dans la liste des pistes.
pub fn existing_subtitle_id(
    existing: &[(i64, String)],
    subtitle: &str,
) -> Option<i64> {
    let key = dedup_key(subtitle);
    existing.iter()
        .find(|(_, ext)| dedup_key(ext) == key)
        .map(|(id, _)| *id)
}

/// Comparaison « naturelle » insensible à la casse : les
/// suites de chiffres se comparent en nombre (épisode 2
/// avant épisode 10), comme l'Explorateur Windows.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (a, b): (Vec<char>, Vec<char>) = (
        a.chars().flat_map(|c| c.to_lowercase()).collect(),
        b.chars().flat_map(|c| c.to_lowercase()).collect(),
    );
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (mut x, mut y) = (i, j);
            while x < a.len() && a[x].is_ascii_digit() { x += 1; }
            while y < b.len() && b[y].is_ascii_digit() { y += 1; }
            // Nombre : d'abord le nombre de chiffres
            // significatifs, puis l'ordre lexicographique.
            let na: String = a[i..x].iter().collect::<String>()
                .trim_start_matches('0').to_string();
            let nb: String = b[j..y].iter().collect::<String>()
                .trim_start_matches('0').to_string();
            match na.len().cmp(&nb.len()).then_with(|| na.cmp(&nb)) {
                Ordering::Equal => { i = x; j = y; continue; }
                other => return other,
            }
        }
        match a[i].cmp(&b[j]) {
            Ordering::Equal => { i += 1; j += 1; }
            other => return other,
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// Borne des listes dépliées dans UN dossier déposé :
/// au-delà, ce n'est plus un geste d'utilisateur mais une
/// bibliothèque entière ; les listes en surplus sont
/// comptées ignorées, jamais lues en silence.
pub const MAX_DROP_FOLDER_PLAYLISTS: usize = 20;

/// Liste locale tapée dans le champ adresse (chemin,
/// chemin relatif au dossier courant, ou URI `file://`,
/// guillemets acceptés) : dépliée comme au lancement et
/// au dépôt, titres et absents grisés compris. Rend
/// `None` si la saisie n'est pas une liste locale (flux
/// réseau `.m3u8` HLS compris : libmpv le lit tel quel),
/// `Some((éléments, ignorés))` sinon — éléments vide si
/// la liste est introuvable ou sans média, à l'appelant
/// de le dire franchement plutôt que de tenter un
/// `loadfile` voué à échouer en silence.
pub fn address_playlist_items(
    input: &str,
    exists: impl Fn(&str) -> bool,
) -> Option<(Vec<LaunchItem>, usize)> {
    let clean = input.trim().trim_matches('"').trim()
        .trim_matches('"').trim();
    if clean.is_empty() || is_stream_url(clean) {
        return None;
    }
    let base = std::env::current_dir()
        .unwrap_or_else(|_| std::path::PathBuf::new());
    let resolved = resolve_playlist_entry(clean, &base)?;
    if !is_playlist_path(std::path::Path::new(&resolved)) {
        return None;
    }
    if !exists(&resolved) {
        return Some((Vec::new(), 1));
    }
    let (expanded, ignored) = expand_playlist_items(
        vec![LaunchItem::new(resolved)], exists);
    Some((launch_items(expanded), ignored))
}

/// Étend un élément déposé : un dossier devient ses médias
/// et sous-titres directs (pas de récursion : déposer un
/// dossier de saison ne doit pas aspirer toute la
/// bibliothèque), triés naturellement par nom, fichiers
/// cachés écartés. Les listes du dossier sont dépliées
/// (bornées, anti-cycle partagé entre elles) et leurs
/// entrées passent EN PREMIER, dans l'ordre de la liste,
/// titres annoncés compris ; les médias directs non déjà
/// dans une liste suivent, les doublons sont écartés par
/// `classify_dropped` au profit de l'entrée de liste.
/// `budget` borne le scan TOTAL d'un dépôt
/// (plusieurs dossiers compris) pour ne pas figer
/// l'interface ; chaque entrée examinée le consomme.
/// Rend (chemins retenus, nombre écarté : non-médias du
/// dossier, cachés, sous-dossiers, surplus de budget).
/// Un fichier (ou un chemin absent) passe tel quel : le
/// tri se fait dans `classify_dropped`.
pub fn expand_dropped_path(
    path: &std::path::Path,
    budget: &mut usize,
) -> (Vec<LaunchItem>, usize) {
    if !path.is_dir() {
        // Caché déposé directement : écarté aussi, même
        // contrat que dans un dossier.
        let hidden = path.file_name()
            .map(|n| n.to_string_lossy().starts_with('.'))
            .unwrap_or(false);
        if hidden {
            return (Vec::new(), 1);
        }
        // Liste déposée directement : dépliée en ses médias
        // (absents gardés grisés, non-médias comptés ignorés).
        if is_playlist_path(path) {
            return expand_playlist_items(
                vec![LaunchItem::new(path.to_string_lossy().into_owned())],
                |item| std::path::Path::new(item).is_file(),
            );
        }
        return (vec![LaunchItem::new(path.to_string_lossy().into_owned())], 0);
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return (Vec::new(), 1);
    };
    let mut names: Vec<(String, String)> = Vec::new();
    let mut playlists: Vec<(String, String)> = Vec::new();
    let mut ignored = 0usize;
    for entry in entries {
        if *budget == 0 {
            // Arrêt net : continuer à compter les entrées
            // restantes monopoliserait l'interface sur un
            // dossier gigantesque. Au moins une écartée.
            ignored += 1;
            break;
        }
        *budget -= 1;
        let Ok(entry) = entry else { ignored += 1; continue };
        let p = entry.path();
        let Some(name) = p.file_name().map(|n| n.to_string_lossy().into_owned())
        else { ignored += 1; continue };
        if name.starts_with('.') || !p.is_file() {
            ignored += 1;
            continue;
        }
        if is_playlist_path(&p) {
            playlists.push((name, p.to_string_lossy().into_owned()));
        } else if is_media_path(&p) || is_subtitle_path(&p) {
            names.push((name, p.to_string_lossy().into_owned()));
        } else {
            ignored += 1;
        }
    }
    let natural = |x: &(String, String), y: &(String, String)| {
        natural_cmp(&x.0, &y.0).then_with(|| x.1.cmp(&y.1))
    };
    names.sort_by(natural);
    playlists.sort_by(natural);
    // Listes du dossier dépliées ensemble : anti-cycle et
    // borne d'entrées partagés, une même liste présente
    // sous deux noms ne double pas la file. Surplus de
    // listes compté ignoré, jamais lu.
    let surplus = playlists.len().saturating_sub(MAX_DROP_FOLDER_PLAYLISTS);
    ignored += surplus;
    playlists.truncate(MAX_DROP_FOLDER_PLAYLISTS);
    let (mut out, playlist_ignored) = expand_playlist_items(
        playlists.into_iter()
            .map(|(_, p)| LaunchItem::new(p)).collect(),
        |item| std::path::Path::new(item).is_file(),
    );
    ignored += playlist_ignored;
    // Médias directs ensuite : aucun titre annoncé, repli
    // nom de fichier ; ceux déjà dans une liste seront
    // écartés comme doublons par `classify_dropped`, au
    // profit de l'entrée de liste et de son titre.
    out.extend(names.into_iter().map(|(_, p)| LaunchItem::new(p)));
    (out, ignored)
}

/// Regroupement temporel d'un dépôt multi-fichiers.
/// Horloge injectée (millisecondes monotones) pour rester
/// testable sans fenêtre.
#[derive(Debug, Default)]
pub struct DropBatch {
    items: Vec<String>,
    last_push_ms: Option<u64>,
    dropped: usize,
}

impl DropBatch {
    pub fn push(&mut self, item: String, now_ms: u64) {
        // Borne dure : un dépôt géant ne doit pas grossir
        // sans fin pendant la fenêtre de regroupement.
        if self.items.len() < MAX_LAUNCH_ITEMS + MAX_DROP_SUBTITLES {
            self.items.push(item);
        } else {
            self.dropped += 1;
        }
        self.last_push_ms = Some(now_ms);
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn dropped_count(&self) -> usize {
        self.dropped
    }

    /// Le dépôt est mûr quand plus rien n'est arrivé depuis
    /// la fenêtre de regroupement.
    pub fn due(&self, now_ms: u64) -> bool {
        match self.last_push_ms {
            Some(last) => now_ms.saturating_sub(last) >= DROP_BATCH_WINDOW_MS,
            None => false,
        }
    }

    /// Millisecondes restantes avant maturité (0 si mûr ou vide).
    pub fn remaining_ms(&self, now_ms: u64) -> u64 {
        match self.last_push_ms {
            Some(last) => DROP_BATCH_WINDOW_MS
                .saturating_sub(now_ms.saturating_sub(last)),
            None => 0,
        }
    }

    /// Éléments regroupés + nombre abandonné au-delà de la
    /// borne (jamais silencieux : l'appelant l'ajoute aux
    /// ignorés du plan).
    pub fn take(&mut self) -> (Vec<String>, usize) {
        self.last_push_ms = None;
        (std::mem::take(&mut self.items), std::mem::take(&mut self.dropped))
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<LaunchItem> {
        items.iter().map(|s| LaunchItem::new(*s)).collect()
    }

    fn vs(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn paths(items: &[LaunchItem]) -> Vec<String> {
        items.iter().map(|i| i.path.clone()).collect()
    }

    #[test]
    fn navigateur_http_https_seulement() {
        for ok in [
            "https://exemple.test/video?id=1",
            "http://exemple.test:8080/flux",
            "HTTPS://Exemple.Test/Video",
            "https://user@exemple.test/v",
        ] {
            assert!(is_browser_url(ok), "{ok}");
        }
        for ko in [
            "rtsp://exemple.test/flux",
            "rtmp://exemple.test/flux",
            "file:///D:/film.mkv",
            "javascript:alert(1)",
            "ms-settings:defaultapps",
            "https://",
            "https:///video",
            "https://exa mple.test/v",
            "https://exemple.test/v\n--evil",
            "https://exemple.test\\@evil.test/",
            "https://exemple.test/\"x",
            "D:/film.mkv",
            "",
        ] {
            assert!(!is_browser_url(ko), "{ko:?}");
            assert!(open_in_browser(ko).is_err(), "{ko:?}");
        }
    }

    #[test]
    fn premier_joue_reste_en_file_dans_l_ordre() {
        let items = launch_items(v(&["D:/b.mkv", "D:/a.mp4", "D:/c.mp3"]));
        let (first, rest) = split_first(items).unwrap();
        assert_eq!(first.path, "D:/b.mkv");
        assert_eq!(rest, v(&["D:/a.mp4", "D:/c.mp3"]));
    }

    #[test]
    fn options_vides_et_non_medias_ecartes() {
        let items = launch_items(v(&[
            "--fullscreen", "", "  ", "D:/notes.txt", "D:/dossier",
            "D:/film.MKV", "-x", "https://exemple.test/video",
        ]));
        assert_eq!(items, v(&["D:/film.MKV", "https://exemple.test/video"]));
        assert_eq!(launch_items(v(&["-film.mkv"])), v(&["-film.mkv"]));
    }

    #[test]
    fn doublons_ecartes_casse_windows() {
        let items = launch_items(v(&["D:/Film.mkv", "d:/film.MKV", "D:/autre.mkv"]));
        assert_eq!(items, v(&["D:/Film.mkv", "D:/autre.mkv"]));
        assert_eq!(launch_items(v(&["D:/Film.mkv", "D:\\film.mkv"])).len(), 1);
        // Variantes lexicales du même fichier (entrée de
        // liste `./ep1.mkv` contre média direct du dossier).
        assert_eq!(dedup_key("D:/saison/./ep1.mkv"), dedup_key("d:\\saison\\ep1.MKV"));
        assert_eq!(dedup_key("D:/saison/sous/../ep1.mkv"), dedup_key("D:/saison/ep1.mkv"));
        assert_eq!(dedup_key("//serveur/partage/./ep1.mkv"),
                   dedup_key("\\\\SERVEUR\\partage\\ep1.mkv"));
        assert_ne!(dedup_key("../ep1.mkv"), dedup_key("ep1.mkv"));
        assert_eq!(launch_items(v(&["D:/saison/./ep1.mkv", "D:/saison/ep1.mkv"])).len(), 1);
    }

    #[test]
    fn guillemets_et_espaces_nettoyes() {
        let items = launch_items(v(&[" \"D:/mon film.mkv\" "]));
        assert_eq!(items, v(&["D:/mon film.mkv"]));
    }

    #[test]
    fn borne_500() {
        let many: Vec<LaunchItem> =
            (0..600).map(|i| LaunchItem::new(format!("D:/f{i}.mkv"))).collect();
        assert_eq!(launch_items(many).len(), MAX_LAUNCH_ITEMS);
    }

    #[test]
    fn rien_d_ouvrable() {
        assert!(split_first(launch_items(v(&["--help", "x.txt"]))).is_none());
        assert!(split_first(Vec::<LaunchItem>::new()).is_none());
    }

    #[test]
    fn dossier_meme_famille_ordre_naturel() {
        // Film ouvert : films du dossier en ordre naturel
        // (2 avant 10), MP3/sous-titres/notes/cachés et
        // doublon de casse écartés.
        let names = vec![
            "ep10.mkv".to_string(), "ep2.mkv".to_string(),
            "EP2.MKV".to_string(), "ep1.mp4".to_string(),
            "musique.mp3".to_string(), "ep2.fr.srt".to_string(),
            "notes.txt".to_string(), ".cache.mkv".to_string(),
        ];
        assert_eq!(
            folder_media_names("ep2.mkv", names),
            vec!["ep1.mp4", "ep2.mkv", "ep10.mkv"]);
        // Morceau ouvert : audio seulement.
        let names = vec![
            "b.flac".to_string(), "a.mp3".to_string(),
            "film.mkv".to_string(),
        ];
        assert_eq!(
            folder_media_names("a.mp3", names),
            vec!["a.mp3", "b.flac"]);
    }

    #[test]
    fn dossier_choisi_absent_ou_non_media_vide() {
        // Course/scan incomplet : jamais de playlist sans
        // le fichier ouvert, l'appelant ouvre seul.
        assert!(folder_media_names(
            "ep3.mkv",
            vec!["ep1.mkv".to_string(), "ep2.mkv".to_string()])
            .is_empty());
        assert!(folder_media_names(
            "notes.txt",
            vec!["notes.txt".to_string(), "ep1.mkv".to_string()])
            .is_empty());
        assert!(folder_media_names("ep1.mkv", Vec::<String>::new())
            .is_empty());
    }

    #[test]
    fn dossier_borne_fenetre_centree_sur_le_choisi() {
        // 600 épisodes, ouvert le 400e : fenêtre de 500
        // centrée, précédent et suivant existent des deux
        // côtés, jamais les 500 premiers.
        let names: Vec<String> = (1..=600)
            .map(|i| format!("ep{i}.mkv")).collect();
        let out = folder_media_names("ep400.mkv", names);
        assert_eq!(out.len(), MAX_FOLDER_PLAYLIST_ITEMS);
        assert_eq!(out.first().map(String::as_str), Some("ep101.mkv"));
        assert_eq!(out.last().map(String::as_str), Some("ep600.mkv"));
        assert!(out.iter().any(|n| n == "ep399.mkv"));
        assert!(out.iter().any(|n| n == "ep401.mkv"));
        // Ouvert le premier : fenêtre depuis le début.
        let names: Vec<String> = (1..=600)
            .map(|i| format!("ep{i}.mkv")).collect();
        let out = folder_media_names("ep1.mkv", names);
        assert_eq!(out.first().map(String::as_str), Some("ep1.mkv"));
        assert_eq!(out.last().map(String::as_str), Some("ep500.mkv"));
    }

    #[test]
    fn titres_de_file() {
        assert_eq!(queue_title("D:/films/Clayface.mkv"), "Clayface.mkv");
        assert_eq!(queue_title("https://exemple.test/v"), "https://exemple.test/v");
        assert_eq!(queue_title("https://user:secret@exemple.test/v"), "https://exemple.test/v");
        assert_eq!(queue_title("https://exemple.test/chemin@segment"), "https://exemple.test/chemin@segment");
        assert_eq!(launch_items(v(&["https://h/A.mkv", "https://h/a.mkv"])).len(), 2);
        assert_ne!(dedup_key("https://h/A.mkv"), dedup_key("https://h/a.mkv"));
        assert_eq!(dedup_key("D:/Film.mkv"), dedup_key("d:\\film.MKV"));
    }

    #[test]
    fn depot_classe_medias_sous_titres_et_reste() {
        let plan = classify_dropped(v(&[
            "D:/ep1.mkv", "D:/ep1.fr.SRT", "D:/notes.txt",
            "D:/ep2.mkv", "d:/EP1.fr.srt", "D:/ep1.mkv",
        ]));
        assert_eq!(plan.media, v(&["D:/ep1.mkv", "D:/ep2.mkv"]));
        assert_eq!(plan.subtitles, vs(&["D:/ep1.fr.SRT"]));
        assert_eq!(plan.ignored, 3);
        assert!(is_subtitle_path(std::path::Path::new("x.ASS")));
        let plan = classify_dropped(v(&["\" D:/film.mkv \""]));
        assert_eq!(plan.media, v(&["D:/film.mkv"]));
        assert!(!is_subtitle_path(std::path::Path::new("x.mkv")));
    }

    #[test]
    fn depot_sous_titres_seuls_et_borne() {
        let many: Vec<LaunchItem> =
            (0..30).map(|i| LaunchItem::new(format!("D:/s{i}.srt"))).collect();
        let plan = classify_dropped(many);
        assert!(plan.media.is_empty());
        assert_eq!(plan.subtitles.len(), MAX_DROP_SUBTITLES);
        assert_eq!(plan.ignored, 10);
        assert_eq!(classify_dropped(Vec::new()), DropPlan::default());
    }

    #[test]
    fn sous_titre_deja_charge_retrouve() {
        let existing = vec![(3, "D:\\subs\\Film.fr.srt".to_string())];
        assert_eq!(existing_subtitle_id(&existing, "d:/subs/film.FR.srt"), Some(3));
        assert_eq!(existing_subtitle_id(&existing, "D:/subs/autre.srt"), None);
    }

    #[test]
    fn sous_titres_associes_radical_et_suffixes() {
        // Radical exact, suffixes langue/marqueurs, casse
        // libre, extensions du dialogue d'ajout.
        for name in [
            "film.srt", "Film.FR.srt", "film-fr.ass", "film_fr.vtt",
            "film.fr-FR.srt", "film.pt_BR.srt", "film.en.forced.srt",
            "film.vostfr.srt", "film 2.srt", "film.sdh.sub",
        ] {
            assert!(is_associated_subtitle_name("film.mkv", name),
                "associé refusé : {name}");
        }
        // Autre film, radical préfixe trompeur, suffixe
        // libre, mauvaise extension : jamais associés.
        for name in [
            "autre.fr.srt", "film2.fr.srt", "filmfr.srt",
            "film.trailer.srt", "film.fanart.srt", "film.fr.txt",
            "film.fr.mkv", "film-.srt",
        ] {
            assert!(!is_associated_subtitle_name("film.mkv", name),
                "non-associé accepté : {name}");
        }
        // Radical à points (année) : le suffixe suit tout
        // le radical, pas le premier point.
        assert!(is_associated_subtitle_name(
            "Film.2024.mkv", "Film.2024.fr.srt"));
        assert!(!is_associated_subtitle_name(
            "Film.2024.mkv", "Film.2025.fr.srt"));
        // Tri stable : exact d'abord, naturel ensuite,
        // doublons de casse dédoublonnés, borne tenue.
        let names = associated_subtitle_names("film.mkv", vs(&[
            "film.en.srt", "autre.srt", "FILM.srt",
            "film.10.srt", "film.2.srt", "film.EN.srt",
        ]));
        assert_eq!(names, vs(&[
            "FILM.srt", "film.2.srt", "film.10.srt", "film.en.srt",
        ]));
        let many: Vec<String> = (0..200)
            .map(|i| format!("film.{i}.srt")).collect();
        assert_eq!(
            associated_subtitle_names("film.mkv", many).len(),
            MAX_ASSOCIATED_SUBTITLES);
        // Audio seul reconnu (menu playlist sans associés).
        assert!(is_audio_path(std::path::Path::new("x.MP3")));
        assert!(!is_audio_path(std::path::Path::new("x.mkv")));
    }

    #[test]
    fn tri_naturel_episodes() {
        use std::cmp::Ordering;
        assert_eq!(natural_cmp("Ep2.mkv", "ep10.mkv"), Ordering::Less);
        assert_eq!(natural_cmp("ep10.mkv", "Ep2.mkv"), Ordering::Greater);
        assert_eq!(natural_cmp("film.mkv", "Film.mkv"), Ordering::Equal);
        assert_eq!(natural_cmp("s01e09", "s01e10"), Ordering::Less);
        assert_eq!(natural_cmp("a", "a1"), Ordering::Less);
    }

    #[test]
    fn dossier_depose_etendu_trie_sans_recursion() {
        let dir = std::env::temp_dir().join(format!(
            "pandia-neuf-drop-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sous-dossier")).unwrap();
        for name in ["ep10.mkv", "ep2.mkv", "ep2.fr.srt", "notes.txt",
                     ".cache.mkv"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        std::fs::write(dir.join("sous-dossier/ep1.mkv"), b"x").unwrap();
        let mut budget = 5000;
        let (expanded, ignored) = expand_dropped_path(&dir, &mut budget);
        // notes.txt + .cache.mkv + sous-dossier écartés.
        assert_eq!(ignored, 3);
        let names: Vec<String> = expanded.iter()
            .map(|p| queue_title(&p.path)).collect();
        assert_eq!(names, vs(&["ep2.fr.srt", "ep2.mkv", "ep10.mkv"]));
        // Un fichier passe tel quel, même non-média.
        assert_eq!(expand_dropped_path(&dir.join("notes.txt"), &mut budget).0.len(), 1);
        // Budget global épuisé : rien retenu, tout compté écarté.
        let (none, ignored) = expand_dropped_path(&dir, &mut 0);
        assert!(none.is_empty());
        assert_eq!(ignored, 1);
        // Caché déposé directement : écarté, compté.
        let (none, ignored) =
            expand_dropped_path(&dir.join(".cache.mkv"), &mut budget);
        assert!(none.is_empty());
        assert_eq!(ignored, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn dossier_depose_liste_depliee_en_premier_sans_doublon() {
        let dir = std::env::temp_dir().join(format!(
            "pandia-neuf-drop-folder-playlist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["ep1.mkv", "ep2.mkv", "bonus.mkv", "ep1.fr.srt"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        // Ordre de la liste inverse du tri naturel, un
        // absent titré, un non-média compté ignoré.
        std::fs::write(dir.join("saison.m3u"), concat!(
            "#EXTM3U\n",
            "#EXTINF:60,Deuxième\n", "ep2.mkv\n",
            "#EXTINF:-1,Perdu\n", "absent.mkv\n",
            "#EXTINF:-1,Premier\n", "ep1.mkv\n",
            "notes.txt\n",
        )).unwrap();
        let mut budget = 5000;
        let (expanded, ignored) = expand_dropped_path(&dir, &mut budget);
        assert_eq!(ignored, 1, "notes.txt de la liste");
        let plan = classify_dropped(expanded);
        let titles: Vec<String> = plan.media.iter()
            .map(|i| i.display_title()).collect();
        // Liste d'abord dans son ordre, absent grisé à sa
        // place, bonus direct ensuite, aucun doublon.
        assert_eq!(titles, vs(&["Deuxième", "Perdu", "Premier", "bonus"]));
        assert!(plan.media[1].missing);
        assert_eq!(plan.subtitles.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn adresse_liste_locale_depliee_flux_intact() {
        let dir = std::env::temp_dir().join(format!(
            "pandia-neuf-address-playlist-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ep1.mkv"), b"x").unwrap();
        std::fs::write(dir.join("liste.m3u"),
            "#EXTINF:30,Un\nep1.mkv\nabsent.mkv\n").unwrap();
        let exists = |item: &str| std::path::Path::new(item).is_file();
        let path = dir.join("liste.m3u").to_string_lossy().into_owned();
        let (items, ignored) =
            address_playlist_items(&format!("\"{path}\""), exists).unwrap();
        assert_eq!(ignored, 0);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].display_title(), "Un");
        assert!(items[1].missing);
        // URI file:// vers la même liste.
        let uri = format!("file://{}", path.replace('\\', "/"));
        let (items, _) = address_playlist_items(&uri, exists).unwrap();
        assert_eq!(items.len(), 2);
        // Flux HLS et média local : pas une liste, l'appelant
        // garde son ouverture habituelle.
        assert!(address_playlist_items(
            "https://exemple.test/flux.m3u8", exists).is_none());
        assert!(address_playlist_items(
            &dir.join("ep1.mkv").to_string_lossy(), exists).is_none());
        // Liste introuvable : dit franchement, pas de loadfile.
        let (items, ignored) = address_playlist_items(
            &dir.join("perdue.m3u").to_string_lossy(), exists).unwrap();
        assert!(items.is_empty());
        assert_eq!(ignored, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn regroupement_depot_fenetre() {
        let mut batch = DropBatch::default();
        assert!(!batch.due(10_000));
        batch.push("D:/a.mkv".into(), 1_000);
        batch.push("D:/b.mkv".into(), 1_100);
        assert!(!batch.due(1_399));
        assert_eq!(batch.remaining_ms(1_200), 200);
        assert!(batch.due(1_400));
        assert_eq!(batch.take(), (vs(&["D:/a.mkv", "D:/b.mkv"]), 0));
        assert!(batch.is_empty());
        assert!(!batch.due(99_999));
    }

    #[test]
    fn depot_bloque_sous_modale() {
        assert!(!ModalState::default().blocks_drop());
        for state in [
            ModalState { crop: true, ..Default::default() },
            ModalState { delogo: true, ..Default::default() },
            ModalState { delete: true, ..Default::default() },
            ModalState { text_edit: true, ..Default::default() },
            ModalState { url: true, ..Default::default() },
        ] {
            assert!(state.blocks_drop(), "{state:?}");
        }
    }

    #[test]
    fn liste_m3u_entrees_dans_l_ordre() {
        let content = "#EXTM3U\r\n#EXTINF:120,Premier\r\n\
            ep1.mkv\r\n\r\n\"D:/Films/ep 2.mp4\"\n\
            https://exemple.test/flux.m3u8\n# commentaire\n";
        assert_eq!(
            paths(&parse_playlist_entries(content, false)),
            vs(&["ep1.mkv", "D:/Films/ep 2.mp4",
                "https://exemple.test/flux.m3u8"]),
        );
    }

    #[test]
    fn liste_pls_triee_par_numero() {
        let content = "[playlist]\nFile2=ep2.mkv\nTitle2=Deux\n\
            file10=ep10.mkv\nFile1=ep1.mkv\nLength1=60\n\
            NumberOfEntries=3\nVersion=2\n";
        assert_eq!(
            paths(&parse_playlist_entries(content, true)),
            vs(&["ep1.mkv", "ep2.mkv", "ep10.mkv"]),
        );
    }

    #[test]
    fn liste_encodages_anciens() {
        // Windows-1252 : « été » et apostrophe typographique
        // ne sont pas de l'UTF-8 valide.
        let cp1252: &[u8] = b"#EXTM3U\nl\x92\xe9t\xe9.mkv\n";
        assert_eq!(decode_playlist_bytes(cp1252), "#EXTM3U\nl’\u{e9}t\u{e9}.mkv\n");
        // UTF-8 avec BOM et UTF-16LE avec BOM.
        assert_eq!(decode_playlist_bytes(b"\xEF\xBB\xBFep1.mkv"), "ep1.mkv");
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter()
            .chain("été.mkv".encode_utf16()
                .flat_map(|unit| unit.to_le_bytes()))
            .collect();
        assert_eq!(decode_playlist_bytes(&utf16), "été.mkv");
        // UTF-8 sans BOM intact.
        assert_eq!(decode_playlist_bytes("été.mkv".as_bytes()), "été.mkv");
        // UTF-16LE sans BOM reconnu à ses octets nuls.
        let utf16_sans_bom: Vec<u8> = "ep1.mkv\n".encode_utf16()
            .flat_map(|unit| unit.to_le_bytes()).collect();
        assert_eq!(decode_playlist_bytes(&utf16_sans_bom), "ep1.mkv\n");
    }

    #[test]
    fn liste_resolution_entrees() {
        let base = std::path::Path::new("/films/saison");
        assert_eq!(
            resolve_playlist_entry("ep1.mkv", base).unwrap(),
            base.join("ep1.mkv").to_string_lossy(),
        );
        assert_eq!(
            resolve_playlist_entry("../ep0.mkv", base).unwrap(),
            base.join("../ep0.mkv").to_string_lossy(),
        );
        assert_eq!(
            resolve_playlist_entry("D:\\Films\\ep2.mkv", base).unwrap(),
            "D:\\Films\\ep2.mkv",
        );
        assert_eq!(
            resolve_playlist_entry("file:///D:/Mes%20Films/%C3%A9t%C3%A9.mkv", base)
                .unwrap(),
            "D:/Mes Films/été.mkv",
        );
        assert_eq!(
            resolve_playlist_entry("file://localhost/films/ep1.mkv", base).unwrap(),
            "/films/ep1.mkv",
        );
        assert_eq!(
            resolve_playlist_entry("file://serveur/partage/ep1.mkv", base).unwrap(),
            "\\\\serveur\\partage\\ep1.mkv",
        );
        // Forme non standard à deux slashs : locale, pas UNC.
        assert_eq!(
            resolve_playlist_entry("file://D:/Films/ep1.mkv", base).unwrap(),
            "D:/Films/ep1.mkv",
        );
        // Relatif à un lecteur, même lecteur que la liste :
        // résolu depuis le dossier de la liste.
        let resolved = resolve_playlist_entry(
            "D:ep1.mkv", std::path::Path::new("D:\\Films")).unwrap();
        assert!(resolved.starts_with("D:\\Films"), "{resolved}");
        assert!(resolved.ends_with("ep1.mkv"), "{resolved}");
        assert_eq!(
            resolve_playlist_entry("https://exemple.test/a.m3u8", base).unwrap(),
            "https://exemple.test/a.m3u8",
        );
        // Schémas étrangers refusés, jamais passés à libmpv.
        assert_eq!(resolve_playlist_entry("ftp://exemple.test/a.mkv", base), None);
        assert_eq!(resolve_playlist_entry("javascript:alert(1)", base), None);
        assert_eq!(resolve_playlist_entry("  ", base), None);
    }

    #[test]
    fn liste_depliee_cycle_et_absents_grises() {
        let dir = std::env::temp_dir().join(format!(
            "pandia-neuf-playlist-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sous")).unwrap();
        for name in ["ep1.mkv", "ep2.mp4", "sous/ep3.mkv"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        // Liste imbriquée + auto-référence (cycle) + absent
        // + non-média + flux : médias et flux sortent dans
        // l'ordre, l'absent sort marqué grisé à sa place,
        // non-média et cycle comptés ignorés.
        std::fs::write(dir.join("sous/suite.m3u"),
            "#EXTM3U\nep3.mkv\n../liste.m3u\n").unwrap();
        std::fs::write(dir.join("liste.m3u"), concat!(
            "#EXTM3U\n#EXTINF:60,Un\nep1.mkv\nabsent.mkv\n",
            "notes.txt\nsous/suite.m3u\n",
            "https://exemple.test/flux\nep2.mp4\n")).unwrap();
        let (items, ignored) = expand_playlist_items(
            vec![LaunchItem::new(dir.join("liste.m3u")
                .to_string_lossy().into_owned())],
            |item| std::path::Path::new(item).is_file(),
        );
        let names: Vec<String> = items.iter()
            .map(|p| queue_title(&p.path)).collect();
        assert_eq!(names, vs(&[
            "ep1.mkv", "absent.mkv", "ep3.mkv",
            "https://exemple.test/flux", "ep2.mp4"]));
        // Seul l'absent est marqué, à sa place d'origine.
        assert_eq!(
            items.iter().map(|i| i.missing).collect::<Vec<_>>(),
            vec![false, true, false, false, false]);
        // Source nommée : seul le flux porte le nom de
        // la liste de l'utilisateur, les films locaux
        // gardent l'affichage historique sans source.
        assert_eq!(
            items.iter().map(|i| i.source.as_deref())
                .collect::<Vec<_>>(),
            vec![None, None, None, Some("liste"), None]);
        // notes.txt + cycle vers liste.m3u.
        assert_eq!(ignored, 2);
        // Dépôt direct de la même liste : même dépliage.
        let mut budget = 5000;
        let (dropped, dropped_ignored) =
            expand_dropped_path(&dir.join("liste.m3u"), &mut budget);
        assert_eq!(dropped.len(), 5);
        assert_eq!(dropped_ignored, 2);
        assert!(dropped[1].missing);
        // Adresse .m3u8 : flux HLS, jamais dépliée.
        let (items, ignored) = expand_playlist_items(
            v(&["https://exemple.test/direct.m3u8"]), |_| true);
        assert_eq!(items, v(&["https://exemple.test/direct.m3u8"]));
        assert_eq!(ignored, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn liste_trop_grosse_ou_illisible_comptee() {
        let dir = std::env::temp_dir().join(format!(
            "pandia-neuf-playlist-grosse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("grosse.m3u"),
            vec![b'x'; (MAX_PLAYLIST_BYTES + 1) as usize]).unwrap();
        let (items, ignored) = expand_playlist_items(
            vec![
                LaunchItem::new(dir.join("grosse.m3u")
                    .to_string_lossy().into_owned()),
                LaunchItem::new(dir.join("absente.m3u")
                    .to_string_lossy().into_owned()),
                LaunchItem::new(dir.join("ep1.mkv")
                    .to_string_lossy().into_owned()),
            ],
            |_| true,
        );
        // Trop grosse : comptée ignorée. Absente : repère
        // grisé à sa place, pas comptée. Le média voisin
        // passe tel quel.
        assert_eq!(items.len(), 2);
        assert!(items[0].missing);
        assert!(items[0].path.ends_with("absente.m3u"));
        assert_eq!(ignored, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn extinf_titre_virgules_duree_et_attributs() {
        let content = concat!(
            "#EXTM3U\n",
            "#EXTINF:3723,Épisode 1, le début, enfin\n",
            "ep1.mkv\n",
            "#EXTINF:-1 tvg-id=\"a,b\" group-title=\"Série, saison 1\",",
            "Épisode 2\n",
            "ep2.mkv\n",
            "#extinf: 60.5 ,Minuscules et espaces acceptés\n",
            "ep3.mkv\n",
        );
        let entries = parse_playlist_entries(content, false);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].title.as_deref(),
            Some("Épisode 1, le début, enfin"));
        assert_eq!(entries[0].duration_secs, Some(3723.0));
        assert_eq!(entries[1].title.as_deref(), Some("Épisode 2"));
        // -1 = durée inconnue, jamais affichée comme un fait.
        assert_eq!(entries[1].duration_secs, None);
        assert_eq!(entries[2].title.as_deref(),
            Some("Minuscules et espaces acceptés"));
        assert_eq!(entries[2].duration_secs, Some(60.5));
        // Guillemet échappé dans un attribut : la virgule
        // qui suit reste dans l'attribut, pas dans le titre.
        let entries = parse_playlist_entries(
            concat!(r#"#EXTINF:-1 tvg-name="a \"b, c\"",Vrai titre"#, "\nep.mkv\n"), false);
        assert_eq!(entries[0].title.as_deref(), Some("Vrai titre"));
    }

    #[test]
    fn extinf_durees_invalides_titre_vide_et_repli() {
        let content = concat!(
            "#EXTINF:-42,Négative\n",
            "a.mkv\n",
            "#EXTINF:abc,Pas un nombre\n",
            "b.mkv\n",
            "#EXTINF:0,Zéro\n",
            "c.mkv\n",
            "#EXTINF:120,\n",
            "d.mkv\n",
            "#EXTINF:120\n",
            "e.mkv\n",
            "#EXTINF:inf,Infini\n",
            "f.mkv\n",
            "g.mkv\n",
        );
        let entries = parse_playlist_entries(content, false);
        assert_eq!(entries.len(), 7);
        for entry in &entries[..3] {
            assert_eq!(entry.duration_secs, None, "{entry:?}");
            assert!(entry.title.is_some(), "{entry:?}");
        }
        // Titre vide ou absent : repli nom de fichier,
        // durée quand même reprise.
        assert_eq!(entries[3].title, None);
        assert_eq!(entries[3].duration_secs, Some(120.0));
        assert_eq!(entries[3].display_title(), "d");
        assert_eq!(entries[4].title, None);
        assert_eq!(entries[4].duration_secs, Some(120.0));
        assert_eq!(entries[5].duration_secs, None);
        // Sans EXTINF : ni titre ni durée, comme avant.
        assert_eq!(entries[6].title, None);
        assert_eq!(entries[6].duration_secs, None);
        assert_eq!(entries[6].display_title(), "g");
    }

    #[test]
    fn extinf_en_attente_directives_et_double() {
        // Une directive entre EXTINF et l'entrée ne perd pas
        // le titre ; un second EXTINF remplace le premier.
        let content = concat!(
            "#EXTINF:10,Premier\n",
            "#EXTGRP:Saison 1\n",
            "a.mkv\n",
            "#EXTINF:10,Écarté\n",
            "#EXTINF:20,Gardé\n",
            "b.mkv\n",
        );
        let entries = parse_playlist_entries(content, false);
        assert_eq!(entries[0].title.as_deref(), Some("Premier"));
        assert_eq!(entries[1].title.as_deref(), Some("Gardé"));
        assert_eq!(entries[1].duration_secs, Some(20.0));
    }

    #[test]
    fn pls_titres_durees_desordonnes() {
        let content = concat!(
            "[playlist]\n",
            "Title2=Deuxième épisode\n",
            "Length2=1800\n",
            "File2=ep2.mkv\n",
            "File1=ep1.mkv\n",
            "Length1=-1\n",
            "Title1=Premier, avec virgule\n",
            "Title1=Doublon écarté\n",
            "File3=ep3.mkv\n",
            "Title3=\n",
            "Length3=abc\n",
            "NumberOfEntries=3\n",
        );
        let entries = parse_playlist_entries(content, true);
        assert_eq!(paths(&entries), vs(&["ep1.mkv", "ep2.mkv", "ep3.mkv"]));
        assert_eq!(entries[0].title.as_deref(),
            Some("Premier, avec virgule"));
        assert_eq!(entries[0].duration_secs, None);
        assert_eq!(entries[1].title.as_deref(),
            Some("Deuxième épisode"));
        assert_eq!(entries[1].duration_secs, Some(1800.0));
        assert_eq!(entries[2].title, None);
        assert_eq!(entries[2].duration_secs, None);
    }

    #[test]
    fn titres_assainis_secrets_et_longueur() {
        // Sauts de ligne et contrôles : jamais d'injection
        // de fausse entrée à la réexportation.
        assert_eq!(
            sanitize_playlist_title("Titre\n#EXTINF:1,Injecté\r\nx.mkv"),
            Some("Titre #EXTINF:1,Injecté  x.mkv".to_string()));
        assert_eq!(sanitize_playlist_title("  \n\t "), None);
        assert_eq!(sanitize_playlist_title(""), None);
        // Identifiants d'adresse retirés du titre aussi,
        // @ ordinaire et @ de chemin intacts.
        assert_eq!(
            sanitize_playlist_title(
                "Direct https://user:secret@exemple.test/flux"),
            Some("Direct https://exemple.test/flux".to_string()));
        assert_eq!(
            sanitize_playlist_title("Rencontre @ Paris"),
            Some("Rencontre @ Paris".to_string()));
        assert_eq!(
            sanitize_playlist_title("https://exemple.test/chemin@segment"),
            Some("https://exemple.test/chemin@segment".to_string()));
        // Longueur bornée en caractères, pas en octets.
        let long = "é".repeat(400);
        assert_eq!(
            sanitize_playlist_title(&long).unwrap().chars().count(),
            MAX_PLAYLIST_TITLE_CHARS);
        // Titre EXTINF piégé lu depuis une liste.
        let entries = parse_playlist_entries(
            "#EXTINF:-1,https://user:secret@exemple.test/v\n\
             https://user:secret@exemple.test/v\n", false);
        assert_eq!(entries[0].title.as_deref(),
            Some("https://exemple.test/v"));
        assert_eq!(entries[0].display_title(),
            "https://exemple.test/v");
    }

    #[test]
    fn doublon_meme_fichier_premier_titre_gagne() {
        let content = concat!(
            "#EXTINF:60,Premier titre\n",
            "D:/Films/ep1.mkv\n",
            "#EXTINF:61,Second titre\n",
            "d:\\films\\EP1.MKV\n",
        );
        let items = launch_items(parse_playlist_entries(content, false));
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title.as_deref(), Some("Premier titre"));
        assert_eq!(items[0].duration_secs, Some(60.0));
    }

    #[test]
    fn pls_absent_grise_et_helpers_absence() {
        let dir = std::env::temp_dir().join(format!(
            "pandia-neuf-playlist-pls-absent-{}",
            std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ep1.mkv"), b"x").unwrap();
        std::fs::write(dir.join("liste.pls"), concat!(
            "[playlist]\nNumberOfEntries=2\n",
            "File1=absent.mkv\nTitle1=Absent PLS\nLength1=120\n",
            "File2=ep1.mkv\nTitle2=Présent\n")).unwrap();
        let (items, ignored) = expand_playlist_items(
            vec![LaunchItem::new(dir.join("liste.pls")
                .to_string_lossy().into_owned())],
            |item| std::path::Path::new(item).is_file(),
        );
        assert_eq!(ignored, 0);
        assert_eq!(items.len(), 2);
        assert!(items[0].missing);
        assert_eq!(items[0].display_title(), "Absent PLS");
        assert_eq!(items[0].duration_secs, Some(120.0));
        assert!(!items[1].missing);
        // Helpers : flux jamais absent, UNC reconnu.
        assert!(!is_local_missing(
            "https://exemple.test/flux", |_| false));
        assert!(is_local_missing("D:\\Films\\absent.mkv", |_| false));
        assert!(!is_local_missing("D:\\Films\\ep1.mkv", |_| true));
        assert!(is_unc_path("\\\\serveur\\partage\\ep1.mkv"));
        assert!(is_unc_path("//serveur/partage/ep1.mkv"));
        assert!(!is_unc_path("D:\\Films\\ep1.mkv"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn liste_depliee_titres_et_durees_propages() {
        let dir = std::env::temp_dir().join(format!(
            "pandia-neuf-playlist-titres-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ep1.mkv"), b"x").unwrap();
        std::fs::write(dir.join("liste.m3u"), concat!(
            "#EXTM3U\n",
            "#EXTINF:3723,Épisode un\n",
            "ep1.mkv\n",
            "#EXTINF:-1,Absent mais titré\n",
            "absent.mkv\n",
            "#EXTINF:-1,Flux direct\n",
            "https://exemple.test/flux\n",
        )).unwrap();
        let (items, ignored) = expand_playlist_items(
            vec![LaunchItem::new(dir.join("liste.m3u")
                .to_string_lossy().into_owned())],
            |item| std::path::Path::new(item).is_file(),
        );
        // L'absent reste affiché grisé, titre gardé,
        // jamais compté ignoré en silence.
        assert_eq!(ignored, 0);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].display_title(), "Épisode un");
        assert_eq!(items[0].duration_secs, Some(3723.0));
        assert!(!items[0].missing);
        assert_eq!(items[1].display_title(), "Absent mais titré");
        assert!(items[1].missing);
        assert_eq!(items[2].display_title(), "Flux direct");
        assert!(!items[2].missing, "un flux n'est jamais absent");
        // Dépôt direct de la liste : mêmes titres, absent
        // gardé dans le plan de dépôt.
        let mut budget = 5000;
        let (dropped, _) =
            expand_dropped_path(&dir.join("liste.m3u"), &mut budget);
        let plan = classify_dropped(dropped);
        assert_eq!(plan.media.len(), 3);
        assert_eq!(plan.media[0].display_title(), "Épisode un");
        assert!(plan.media[1].missing);
        assert_eq!(plan.ignored, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn liste_imbriquee_absente_grisee_titre_garde() {
        let dir = std::env::temp_dir().join(format!(
            "pandia-neuf-playlist-imbriquee-absente-{}",
            std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("principale.m3u"), concat!(
            "#EXTM3U\n#EXTINF:60,Un\nep1.mkv\n",
            "#EXTINF:-1,Saison perdue\nperdue.m3u\n",
            "#EXTINF:60,Deux\nep2.mkv\n")).unwrap();
        let (items, ignored) = expand_playlist_items(
            vec![LaunchItem::new(dir.join("principale.m3u")
                .to_string_lossy().into_owned())],
            |p| !p.ends_with("perdue.m3u"),
        );
        assert_eq!(ignored, 0);
        assert_eq!(items.len(), 3);
        assert!(items[1].missing);
        assert_eq!(items[1].title.as_deref(), Some("Saison perdue"));
        // Le repère traverse launch_items (grisé), une liste
        // non marquée absente reste écartée comme avant.
        let kept = launch_items(items);
        assert_eq!(kept.len(), 3);
        assert!(kept[1].missing);
        assert!(launch_items(vec![LaunchItem::new(
            dir.join("perdue.m3u").to_string_lossy().into_owned())])
            .is_empty());
        // Même restaurée, une liste en playlist ne se joue
        // jamais telle quelle ; un média restauré, si.
        assert!(is_unplayable_local("D:\\Films\\perdue.m3u", |_| true));
        assert!(!is_unplayable_local("D:\\Films\\ep1.mkv", |_| true));
        assert!(is_unplayable_local("D:\\Films\\ep1.mkv", |_| false));
        assert!(!is_unplayable_local(
            "https://exemple.test/flux.m3u8", |_| false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn plan_reverification_tournant_au_dela_de_100() {
        // 250 absents locaux + 20 UNC + présents/flux/listes
        // qui ne doivent jamais entrer dans le plan.
        let mut owned: Vec<(bool, String)> = (0..250)
            .map(|i| (true, format!("D:\\Films\\ep{i}.mkv")))
            .collect();
        owned.extend((0..20).map(|i| {
            (true, format!("\\\\nas\\films\\ep{i}.mkv"))
        }));
        owned.push((false, "D:\\Films\\present.mkv".into()));
        owned.push((true, "https://exemple.test/flux".into()));
        owned.push((true, "D:\\Films\\perdue.m3u".into()));
        let refs: Vec<(bool, &str, bool)> = owned.iter()
            .map(|(m, p)| (*m, p.as_str(), is_unc_path(p))).collect();
        let mut seen_local = std::collections::HashSet::new();
        let mut seen_unc = std::collections::HashSet::new();
        let (mut lc, mut uc) = (0usize, 0usize);
        for _ in 0..4 {
            let plan = plan_missing_recheck(&refs, lc, uc, 100, 8);
            assert!(plan.local.len() <= 100);
            assert!(plan.network.len() <= 8);
            seen_local.extend(plan.local.iter().copied());
            seen_unc.extend(plan.network.iter().copied());
            lc = plan.next_local_cursor;
            uc = plan.next_network_cursor;
        }
        // Rotation complète : aucun absent affamé, présents,
        // flux et liste-repère jamais revérifiés.
        assert_eq!(seen_local.len(), 250);
        assert_eq!(seen_unc.len(), 20);
        // Budgets nuls et liste vide : plan vide, pas de panique.
        let vide = plan_missing_recheck(&[], 5, 5, 100, 8);
        assert!(vide.local.is_empty() && vide.network.is_empty());
        let zero = plan_missing_recheck(&refs, 0, 0, 0, 0);
        assert!(zero.local.is_empty() && zero.network.is_empty());
    }

    #[test]
    fn lettre_mappee_classee_reseau_pas_locale() {
        // Z: mappé sur un NAS, D: local : seul Z part en
        // arrière-plan, jamais sur le thread interface.
        let remote = |letter: char| letter == 'Z';
        assert_eq!(drive_letter_root("Z:\\Films\\ep1.mkv"), Some('Z'));
        assert_eq!(drive_letter_root("z:/Films/ep1.mkv"), Some('Z'));
        assert_eq!(drive_letter_root("Z:relatif.mkv"), None);
        assert_eq!(drive_letter_root("\\\\nas\\films\\ep1.mkv"), None);
        assert!(is_network_path("Z:\\Films\\ep1.mkv", remote));
        assert!(!is_network_path("D:\\Films\\ep1.mkv", remote));
        assert!(is_network_path("\\\\nas\\films\\ep1.mkv", remote));
        let entries = [
            (true, "Z:\\Films\\ep1.mkv", true),
            (true, "D:\\Films\\ep2.mkv", false),
        ];
        let plan = plan_missing_recheck(&entries, 0, 0, 100, 8);
        assert_eq!(plan.network, vec![0]);
        assert_eq!(plan.local, vec![1]);
    }

    #[test]
    fn garde_reseau_timeout_libere_slots_sans_empiler() {
        use std::time::{Duration, Instant};
        let t0 = Instant::now();
        let mut gate = NetworkRecheckGate::default();
        // 8 slots pleins : le 9e contrôle est refusé.
        let mut generations = Vec::new();
        for i in 0..MAX_NETWORK_RECHECK_IN_FLIGHT {
            generations.push(
                gate.begin(&format!("\\\\nas\\ep{i}.mkv"), t0)
                    .expect("slot libre"));
        }
        assert_eq!(gate.budget(), 0);
        assert!(gate.begin("\\\\nas\\autre.mkv", t0).is_none());
        // Avant le timeout, rien n'expire.
        assert!(gate.expire(
            t0 + NETWORK_RECHECK_TIMEOUT - Duration::from_secs(1))
            .is_empty());
        assert_eq!(gate.in_flight_len(), 8);
        // Au timeout : slots libérés, threads zombies,
        // chemins en refroidissement (pas de re-contrôle
        // immédiat du même NAS muet).
        let t1 = t0 + NETWORK_RECHECK_TIMEOUT;
        assert_eq!(gate.expire(t1).len(), 8);
        assert_eq!(gate.in_flight_len(), 0);
        assert_eq!(gate.zombie_len(), 8);
        assert!(gate.is_blocked("\\\\nas\\ep0.mkv", t1));
        assert!(gate.begin("\\\\nas\\ep0.mkv", t1).is_none());
        // Un autre chemin peut repartir : les slots sont
        // bien libérés malgré le NAS muet.
        let fresh = gate.begin("\\\\autre\\ep.mkv", t1)
            .expect("slot libéré par le timeout");
        assert_eq!(
            gate.finish("\\\\autre\\ep.mkv", fresh),
            NetworkRecheckOutcome::Fresh);
        // Le zombie revient tard : résultat jeté, zombie
        // décompté, refroidissement toujours actif.
        assert_eq!(
            gate.finish("\\\\nas\\ep0.mkv", generations[0]),
            NetworkRecheckOutcome::Zombie);
        assert_eq!(gate.zombie_len(), 7);
        assert!(gate.is_blocked("\\\\nas\\ep0.mkv", t1));
        // Refroidissement écoulé : re-contrôle possible, et
        // un second retour du même zombie est inconnu.
        let t2 = t1 + NETWORK_RECHECK_COOLDOWN;
        assert!(!gate.is_blocked("\\\\nas\\ep0.mkv", t2));
        assert_eq!(
            gate.finish("\\\\nas\\ep0.mkv", generations[0]),
            NetworkRecheckOutcome::Unknown);
        let again = gate.begin("\\\\nas\\ep0.mkv", t2)
            .expect("re-contrôle après refroidissement");
        assert_ne!(again, generations[0]);
    }

    #[test]
    fn garde_reseau_plafond_zombies_et_generation() {
        use std::time::Instant;
        let t0 = Instant::now();
        let mut gate = NetworkRecheckGate::default();
        // Deux vagues expirées = plafond de zombies :
        // plus aucun contrôle réseau ne part tant qu'un
        // zombie n'est pas revenu (threads pendus bornés).
        for wave in 0..2 {
            for i in 0..MAX_NETWORK_RECHECK_IN_FLIGHT {
                gate.begin(
                    &format!("\\\\nas{wave}\\ep{i}.mkv"), t0)
                    .expect("slot libre");
            }
            gate.expire(t0 + NETWORK_RECHECK_TIMEOUT);
        }
        assert_eq!(gate.zombie_len(), MAX_NETWORK_RECHECK_ZOMBIES);
        assert_eq!(gate.budget(), 0);
        let t1 = t0 + NETWORK_RECHECK_TIMEOUT
            + NETWORK_RECHECK_COOLDOWN;
        gate.expire(t1);
        assert!(gate.begin("\\\\neuf\\ep.mkv", t1).is_none());
        // Un zombie revient : un slot de lancement rouvre.
        // (Génération 1 = premier contrôle de la 1re vague.)
        assert_eq!(
            gate.finish("\\\\nas0\\ep0.mkv", 1),
            NetworkRecheckOutcome::Zombie);
        assert!(gate.budget() > 0);
        // Annulation d'un spawn raté : slot libéré, ni
        // zombie ni refroidissement.
        let generation = gate.begin("\\\\neuf\\ep.mkv", t1)
            .expect("budget rouvert");
        gate.cancel("\\\\neuf\\ep.mkv", generation);
        assert!(!gate.is_blocked("\\\\neuf\\ep.mkv", t1));
        assert_eq!(gate.in_flight_len(), 0);
    }

    #[test]
    fn garde_reseau_amnistie_zombies_jamais_revenus() {
        use std::time::Instant;
        let t0 = Instant::now();
        let mut gate = NetworkRecheckGate::default();
        // Plafond de zombies atteint, aucun thread ne
        // revient jamais : sans amnistie, les
        // revérifications réseau seraient fermées pour
        // toute la session.
        for wave in 0..2 {
            for i in 0..MAX_NETWORK_RECHECK_IN_FLIGHT {
                gate.begin(
                    &format!("\\\\nas{wave}\\ep{i}.mkv"), t0)
                    .expect("slot libre");
            }
            gate.expire(t0 + NETWORK_RECHECK_TIMEOUT);
        }
        assert_eq!(gate.budget(), 0);
        // Amnistie écoulée : budget rouvert, et le zombie
        // amnistié qui reviendrait est inconnu, sans
        // toucher un contrôle plus récent du même chemin.
        let t1 = t0 + NETWORK_RECHECK_TIMEOUT
            + NETWORK_RECHECK_ZOMBIE_AMNESTY;
        gate.expire(t1);
        assert_eq!(gate.zombie_len(), 0);
        assert!(gate.budget() > 0);
        let fresh = gate.begin("\\\\nas0\\ep0.mkv", t1)
            .expect("budget rouvert par l'amnistie");
        assert_eq!(
            gate.finish("\\\\nas0\\ep0.mkv", 1),
            NetworkRecheckOutcome::Unknown);
        assert_eq!(gate.in_flight_len(), 1);
        assert_eq!(
            gate.finish("\\\\nas0\\ep0.mkv", fresh),
            NetworkRecheckOutcome::Fresh);
    }

    #[test]
    fn chemins_etendus_classes_correctement() {
        let remote = |letter: char| letter == 'Z';
        // UNC étendu : réseau. Lettre étendue mappée :
        // réseau. Lettre étendue locale : locale, pas
        // envoyée en arrière-plan par erreur.
        assert!(is_unc_path("\\\\?\\UNC\\nas\\films\\ep1.mkv"));
        assert!(is_network_path("\\\\?\\UNC\\nas\\films\\ep1.mkv", remote));
        assert_eq!(drive_letter_root("\\\\?\\Z:\\Films\\ep1.mkv"), Some('Z'));
        assert!(is_network_path("\\\\?\\Z:\\Films\\ep1.mkv", remote));
        assert!(!is_unc_path("\\\\?\\C:\\Films\\ep1.mkv"));
        assert!(!is_network_path("\\\\?\\C:\\Films\\ep1.mkv", remote));
    }

    #[test]
    fn verdict_type_lecteur_conservateur() {
        // Distant, inconnu et sans racine (lettre mappée
        // déconnectée, NAS tombé) : arrière-plan. Types
        // locaux connus : thread interface.
        assert!(drive_type_is_network(4)); // DRIVE_REMOTE
        assert!(drive_type_is_network(1)); // DRIVE_NO_ROOT_DIR
        assert!(drive_type_is_network(0)); // DRIVE_UNKNOWN
        assert!(!drive_type_is_network(2)); // amovible
        assert!(!drive_type_is_network(3)); // fixe
        assert!(!drive_type_is_network(5)); // CD-ROM
        assert!(!drive_type_is_network(6)); // RAM
    }


    #[test]
    fn iptv_group_title_et_extgrp() {
        let entries = parse_playlist_entries(concat!(
            "#EXTM3U\n",
            "#EXTINF:-1 tvg-id=\"a\" group-title=\"Sport, direct\",Chaîne A\n",
            "https://exemple.test/a.m3u8\n",
            "#EXTGRP:Infos\n",
            "#EXTINF:-1,Chaîne B\nhttps://exemple.test/b.m3u8\n",
            "#EXTINF:-1 group-title=\"https://user:secret@exemple.test\",Chaîne C\n",
            "https://exemple.test/c.m3u8\n"), false);
        assert_eq!(entries[0].group.as_deref(), Some("Sport, direct"));
        assert_eq!(entries[1].group.as_deref(), Some("Infos"));
        assert_eq!(entries[2].group.as_deref(),
            Some("https://exemple.test"));
        let fake = parse_playlist_entries(
            "#EXTINF:-1,group-title=\"Faux\"\nhttps://exemple.test/d.m3u8\n", false);
        assert_eq!(fake[0].group, None);
    }

    #[test]
    fn iptv_tvg_logo_assaini_et_initiales() {
        let entries = parse_playlist_entries(concat!(
            "#EXTM3U\n",
            "#EXTINF:-1 tvg-logo=\"https://exemple.test/a,b.png\" group-title=\"Sport\",Chaîne A\n",
            "https://exemple.test/a.m3u8\n",
            "#EXTINF:-1,Chaîne B tvg-logo=\"https://exemple.test/faux.png\"\n",
            "https://exemple.test/b.m3u8\n",
            "#EXTINF:-1 tvg-logo=\"file:///secret.png\",Chaîne C\n",
            "https://exemple.test/c.m3u8\n"), false);
        assert_eq!(entries[0].logo.as_deref(),
            Some("https://exemple.test/a,b.png"));
        assert_eq!(entries[1].logo, None);
        assert_eq!(entries[2].logo, None);
        assert_eq!(logo_initials("Chaîne A"), "CA");
        assert_eq!(logo_initials("  7 sur 7"), "7S");
        assert_eq!(logo_initials("TF1"), "TF");
        assert_eq!(logo_initials("!!!"), "");
        assert_eq!(logo_initials("ßa ßb"), "SS");
        // Monogramme : flux toujours, fichier local jamais.
        assert_eq!(channel_monogram("Chaîne A", true), "CA");
        assert_eq!(channel_monogram("Chaîne A", false), "");
        assert_eq!(channel_monogram("!!!", true), "");
    }

    #[test]
    fn iptv_entetes_extvlcopt_sans_fuite_suivant() {
        // Directives après l'EXTINF (ordre courant) et
        // avant (autre ordre réel) ; la chaîne suivante
        // sans directive n'hérite de rien.
        let entries = parse_playlist_entries(concat!(
            "#EXTM3U\n",
            "#EXTINF:-1,Chaîne A\n",
            "#EXTVLCOPT:http-user-agent=Agent A/1.0 (Test, FR)\n",
            "#EXTVLCOPT:http-referrer=https://exemple.test/page\n",
            "https://exemple.test/a.m3u8\n",
            "#EXTINF:-1,Chaîne B\n",
            "https://exemple.test/b.m3u8\n",
            "#EXTVLCOPT:http-user-agent=Agent C\n",
            "#EXTINF:-1,Chaîne C\n",
            "https://exemple.test/c.m3u8\n"), false);
        assert_eq!(entries[0].headers.user_agent.as_deref(),
            Some("Agent A/1.0 (Test, FR)"));
        assert_eq!(entries[0].headers.referrer.as_deref(),
            Some("https://exemple.test/page"));
        assert!(entries[1].headers.is_empty(),
            "aucune fuite vers la chaîne suivante");
        assert_eq!(entries[2].headers.user_agent.as_deref(),
            Some("Agent C"));
        assert_eq!(entries[2].headers.referrer, None);
    }

    #[test]
    fn iptv_entetes_kodiprop_secrets_ignores() {
        // stream_headers : agent + référent repris,
        // pourcentage-décodés ; Cookie/Authorization
        // jamais stockés ; autres clés KODIPROP ignorées.
        let entries = parse_playlist_entries(concat!(
            "#EXTM3U\n#EXTINF:-1,Chaîne A\n",
            "#KODIPROP:inputstream.adaptive.stream_headers=",
            "User-Agent=Agent%20Kodi%2F2.0&",
            "Referer=https%3A%2F%2Fexemple.test%2Fpage&",
            "Cookie=session%3Dsecret&Authorization=Bearer%20secret\n",
            "#KODIPROP:inputstream.adaptive.license_key=https://exemple.test/cle\n",
            "https://exemple.test/a.m3u8\n"), false);
        assert_eq!(entries[0].headers.user_agent.as_deref(),
            Some("Agent Kodi/2.0"));
        assert_eq!(entries[0].headers.referrer.as_deref(),
            Some("https://exemple.test/page"));
        let debug = format!("{:?}", entries[0]);
        assert!(!debug.contains("Agent Kodi"), "{debug}");
        assert!(!debug.contains("secret"), "{debug}");
    }

    #[test]
    fn iptv_entetes_precedence_et_assainissement() {
        // Dernière valeur valide gagne, champ par champ ;
        // valeur invalide (contrôle, référent avec
        // identifiants, schéma non http) écartée sans
        // effacer la valide ; autres options VLC ignorées.
        let entries = parse_playlist_entries(concat!(
            "#EXTM3U\n#EXTINF:-1,Chaîne A\n",
            "#EXTVLCOPT:http-user-agent=Premier\n",
            "#EXTVLCOPT:http-proxy=https://proxy.test\n",
            "#EXTVLCOPT:http-referrer=https://user:secret@exemple.test/\n",
            "#KODIPROP:inputstream.adaptive.stream_headers=",
            "User-Agent=Dernier&Referer=https://exemple.test/ok#frag\n",
            "https://exemple.test/a.m3u8\n"), false);
        assert_eq!(entries[0].headers.user_agent.as_deref(),
            Some("Dernier"));
        assert_eq!(entries[0].headers.referrer.as_deref(),
            Some("https://exemple.test/ok"));
        // Bornes et contrôles, en direct.
        assert_eq!(sanitize_user_agent(" Agent\tX "), None);
        assert_eq!(sanitize_user_agent(&"a".repeat(513)), None);
        assert!(sanitize_user_agent(&"a".repeat(512)).is_some());
        assert_eq!(sanitize_referrer("javascript:alert(1)"), None);
        assert_eq!(sanitize_referrer("https://exemple.test/a b"), None);
        assert_eq!(
            sanitize_user_agent("Voir https://user:secret@exemple.test/x")
                .as_deref(),
            Some("Voir https://exemple.test/x"));
    }

    #[test]
    fn iptv_entetes_suffixe_url_casse_et_pourcentage() {
        // Forme `adresse|User-Agent=…&Referer=…` des
        // listes IPTV : casse libre, valeurs
        // pourcentage-décodées (`+` littéral), suffixe
        // retiré de l'adresse gardée (query comprise),
        // alias `Referrer` repris, aucune fuite vers la
        // chaîne suivante.
        let entries = parse_playlist_entries(concat!(
            "#EXTM3U\n",
            "#EXTINF:-1,Chaîne A\n",
            "https://exemple.test/a.m3u8?token=abc",
            "|uSeR-aGeNt=Agent%20Suffixe%2F1.0+Plus&",
            "REFERER=https%3A%2F%2Fexemple.test%2Fpage%3Fx%3D1\n",
            "#EXTINF:-1,Chaîne B\n",
            "https://exemple.test/b.m3u8",
            "|ReFeRrEr=https://exemple.test/b\n",
            "#EXTINF:-1,Chaîne C\n",
            "https://exemple.test/c.m3u8\n"), false);
        assert_eq!(entries[0].path,
            "https://exemple.test/a.m3u8?token=abc");
        assert_eq!(entries[0].headers.user_agent.as_deref(),
            Some("Agent Suffixe/1.0+Plus"));
        assert_eq!(entries[0].headers.referrer.as_deref(),
            Some("https://exemple.test/page?x=1"));
        assert_eq!(entries[1].path, "https://exemple.test/b.m3u8");
        assert_eq!(entries[1].headers.user_agent, None);
        assert_eq!(entries[1].headers.referrer.as_deref(),
            Some("https://exemple.test/b"));
        assert!(entries[2].headers.is_empty(),
            "aucune fuite vers la chaîne suivante");
    }

    #[test]
    fn iptv_entetes_suffixe_url_priorite_directives() {
        // Priorité : le suffixe, collé à l'adresse et lu
        // en dernier, gagne champ par champ sur
        // `#EXTVLCOPT` et `#KODIPROP` ; un champ absent
        // du suffixe garde la valeur des directives, et
        // une valeur de suffixe invalide (contrôle
        // décodé, référent avec identifiants) n'efface
        // pas la valeur valide déjà annoncée — mais le
        // suffixe reconnu est retiré quand même.
        let entries = parse_playlist_entries(concat!(
            "#EXTM3U\n#EXTINF:-1,Chaîne A\n",
            "#EXTVLCOPT:http-user-agent=Directive\n",
            "#EXTVLCOPT:http-referrer=https://exemple.test/directive\n",
            "#KODIPROP:inputstream.adaptive.stream_headers=",
            "User-Agent=Kodi&Referer=https://exemple.test/kodi\n",
            "https://exemple.test/a.m3u8",
            "|User-Agent=Premier&user-agent=Suffixe\n",
            "#EXTINF:-1,Chaîne B\n",
            "#EXTVLCOPT:http-user-agent=Directive B\n",
            "#EXTVLCOPT:http-referrer=https://exemple.test/b\n",
            "https://exemple.test/b.m3u8",
            "|User-Agent=Mauvais%0AInjecte&",
            "Referer=https://user:secret@exemple.test/\n"), false);
        assert_eq!(entries[0].path, "https://exemple.test/a.m3u8");
        assert_eq!(entries[0].headers.user_agent.as_deref(),
            Some("Suffixe"),
            "suffixe prioritaire, dernière valeur valide du suffixe");
        assert_eq!(entries[0].headers.referrer.as_deref(),
            Some("https://exemple.test/kodi"),
            "champ absent du suffixe : directive gardée");
        assert_eq!(entries[1].path, "https://exemple.test/b.m3u8");
        assert_eq!(entries[1].headers.user_agent.as_deref(),
            Some("Directive B"));
        assert_eq!(entries[1].headers.referrer.as_deref(),
            Some("https://exemple.test/b"));
    }

    #[test]
    fn iptv_entetes_suffixe_url_secrets_et_barres() {
        // `Cookie`/`Authorization` et clés inconnues d'un
        // suffixe reconnu : ignorés, jamais stockés, et
        // le suffixe entier part avec eux (aucun secret
        // ne reste dans l'adresse gardée, même si ce
        // sont les seules clés). En revanche une adresse
        // avec `|` sans clé reconnue, ou un suffixe mal
        // formé, reste intacte en entier, sans en-tête
        // repris à moitié. Un `|` dans le chemin avant
        // le vrai suffixe ne gêne pas.
        let entries = parse_playlist_entries(concat!(
            "#EXTM3U\n",
            "https://exemple.test/a.m3u8|User-Agent=Agent&",
            "Cookie=session%3Dsecret&",
            "Authorization=Bearer%20secret&X-Custom=ignore\n",
            "https://exemple.test/b.m3u8|",
            "cookie=session%3Dsecret&AUTHORIZATION=Bearer%20secret\n",
            "https://exemple.test/c.m3u8|X-Custom=foo\n",
            "https://exemple.test/film|partie.m3u8\n",
            "https://exemple.test/e.m3u8|User-Agent=Agent&sans-egal\n",
            "https://exemple.test/a|b.m3u8|User-Agent=Agent F\n",
            "rtsp://exemple.test/g|User-Agent=Agent G\n",
            "films/h|User-Agent=Agent H.mkv\n"), false);
        assert_eq!(entries[0].path, "https://exemple.test/a.m3u8");
        assert_eq!(entries[0].headers.user_agent.as_deref(),
            Some("Agent"));
        assert_eq!(entries[1].path, "https://exemple.test/b.m3u8");
        assert!(entries[1].headers.is_empty());
        for entry in &entries[..2] {
            let debug = format!("{entry:?}");
            assert!(!entry.path.contains("secret"), "{}", entry.path);
            assert!(!debug.contains("secret"), "{debug}");
        }
        assert_eq!(entries[2].path,
            "https://exemple.test/c.m3u8|X-Custom=foo");
        assert!(entries[2].headers.is_empty());
        assert_eq!(entries[3].path,
            "https://exemple.test/film|partie.m3u8");
        assert!(entries[3].headers.is_empty());
        assert_eq!(entries[4].path,
            "https://exemple.test/e.m3u8|User-Agent=Agent&sans-egal");
        assert!(entries[4].headers.is_empty(),
            "suffixe mal formé : rien repris à moitié");
        assert_eq!(entries[5].path, "https://exemple.test/a|b.m3u8");
        assert_eq!(entries[5].headers.user_agent.as_deref(),
            Some("Agent F"));
        // Flux non http : suffixe retiré de l'adresse
        // jouée ; les en-têtes restent écartés plus loin
        // pour tout ce qui n'est pas http/https.
        assert_eq!(entries[6].path, "rtsp://exemple.test/g");
        // Chemin local : jamais touché.
        assert_eq!(entries[7].path, "films/h|User-Agent=Agent H.mkv");
        assert!(entries[7].headers.is_empty());
    }

    #[test]
    fn iptv_entetes_loadfile_options_par_fichier() {
        let headers = HttpHeaders {
            user_agent: Some("Agent, avec virgule: et %".into()),
            referrer: Some("https://exemple.test/page".into()),
        };
        // Forme mpv 0.38+ : flags, indice -1 ignoré,
        // options quotées en longueur fixe (octets).
        assert_eq!(
            mpv_loadfile_args(
                "https://exemple.test/a.m3u8", "append", &headers),
            vec![
                "loadfile", "https://exemple.test/a.m3u8", "append",
                "-1",
                "user-agent=%25%Agent, avec virgule: et %,\
                 referrer=%25%https://exemple.test/page",
            ]);
        // Sans en-tête : forme historique inchangée.
        assert_eq!(
            mpv_loadfile_args(
                "https://exemple.test/b.m3u8", "append",
                &HttpHeaders::EMPTY),
            vec!["loadfile", "https://exemple.test/b.m3u8", "append"]);
        // Fichier local et rtsp : jamais d'options HTTP.
        for path in ["/films/a.mkv", "rtsp://exemple.test/a"] {
            assert_eq!(
                mpv_loadfile_args(path, "replace", &headers).len(), 3,
                "{path}");
        }
        // Réinsertion à la même place, options comprises.
        assert_eq!(
            mpv_loadfile_insert_at_args(
                "https://exemple.test/a.m3u8", 2, &headers)[..4],
            ["loadfile", "https://exemple.test/a.m3u8",
             "insert-at", "2"]);
        // Longueur en octets UTF-8, pas en caractères.
        let accents = HttpHeaders {
            user_agent: Some("Agent é".into()),
            referrer: None,
        };
        assert_eq!(accents.mpv_options().as_deref(),
            Some("user-agent=%8%Agent é"));
    }

    #[test]
    fn iptv_entetes_effaces_hors_http_au_lancement() {
        let mut item = LaunchItem::new("/films/a.mkv");
        item.headers.user_agent = Some("Agent".into());
        let items = launch_items(vec![item]);
        assert!(items[0].headers.is_empty());
        let mut item = LaunchItem::new("https://exemple.test/a.m3u8");
        item.headers.user_agent = Some("Agent\nInjecté".into());
        let items = launch_items(vec![item]);
        assert!(items[0].headers.is_empty(),
            "contrôle rejeté en défense en profondeur");
    }
}
