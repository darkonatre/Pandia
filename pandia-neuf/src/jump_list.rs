//! Identité d'application Windows et récents Shell
//! (équivalent Windows du Dock/récents IINA) : un
//! AppUserModelID stable posé tôt au démarrage, le même
//! sur les raccourcis installés (Bureau + Menu démarrer,
//! `packaging/install.ps1`), et `SHAddToRecentDocs` en
//! attribution explicite (`SHARD_APPIDINFOIDLIST` :
//! PIDL absolu + `pszAppID = Pandia.PandiaNeuf`) pour
//! chaque média réellement chargé, afin que la Jump
//! List de la barre des tâches se rattache à Pandia
//! installé plutôt qu'à l'association du type de
//! fichier ou à un processus anonyme. L'attribution
//! explicite est nécessaire : `SHARD_PATHW` seul laisse
//! le Shell attribuer l'élément selon ses règles
//! (association), pas forcément à Pandia.
//!
//! Sort des Récents globaux (documentation Microsoft
//! de `SHAddToRecentDocs`) : l'appel met à jour les
//! listes Récents/Fréquents de la Jump List de
//! l'application associée ET ajoute un raccourci dans
//! le dossier Récents de l'utilisateur
//! (`FOLDERID_Recent`) ; seules les variantes lien
//! (`IShellLink`) échappent au dossier Récents. Pandia
//! assume donc les deux traces, dites dans l'aide du
//! réglage historique. Cliquer un récent de la Jump
//! List relance l'application associée à l'élément
//! (attribution explicite ci-dessus) ; cliquer le
//! raccourci du dossier Récents, lui, suit
//! l'association Windows du type de fichier : Pandia
//! ne s'ouvre alors que s'il est le choix de
//! l'utilisateur pour ce type. Visibilité sans forcer
//! les associations : l'installation par défaut
//! enregistre `HKCU\Software\Classes\Applications\
//! PandiaNeuf.exe` (`FriendlyAppName`, `DefaultIcon`,
//! `shell\open\command`) SANS `SupportedTypes` ni
//! `NoOpenWith` — exactement les conditions Microsoft
//! pour que `SHAddToRecentDocs` enregistre
//! automatiquement, par utilisateur, le type lu pour
//! Pandia (aucun `UserChoice`, aucun défaut forcé).
//! Avec `-RegisterAssociations`, les `SupportedTypes`
//! et capacités existants déclarent déjà tous les
//! types ajoutés ici. Une clé `Applications` étrangère
//! ou partielle fait refuser l'installation/mise à
//! jour avant modification (propriété stricte,
//! `packaging/*.ps1`) plutôt qu'être écrasée.
//!
//! Vie privée : aucun ajout si le réglage existant
//! `general.record_history` est coupé (aucun réglage
//! doublon inventé), aucun chemin dans les journaux ni
//! le diagnostic, jamais d'URL/flux, jamais une liste
//! `.m3u`/`.m3u8`/`.pls` non dépliée, jamais un absent
//! grisé ni une simple tentative d'ouverture : seul un
//! `FileLoaded` libmpv confirmé après stabilisation de
//! l'identité du média courant ajoute aux récents.
//! Chemins UNC gardés (média réseau local/NAS, comme
//! l'historique Pandia existant qui les enregistre
//! déjà : pas d'incohérence créée) et dits dans
//! l'aide du réglage.
//!
//! Hors thread interface : `ILCreateFromPathW` peut
//! pendre sur un NAS muet, donc l'ajout Shell tourne
//! sur un worker borné — un seul en vol, un seul en
//! file (le dernier confirmé remplace l'attente,
//! jamais d'empilement de threads ni de rafale de
//! récents périmés). Le worker initialise COM en STA
//! (`CoInitializeEx`, équilibré par `CoUninitialize`)
//! avant les API Shell, qui s'appuient sur les objets
//! COM du namespace Shell ; échec d'initialisation ou
//! de PIDL = aucun ajout, retour au tracker, clé de
//! doublon non marquée (rejouer le film retentera).
//! La clé n'est marquée qu'après PIDL créé et appel
//! `SHAddToRecentDocs` fait. Échec de spawn = aucun
//! ajout, pas de crash. Couper l'historique jette
//! l'attente en file ; l'appel déjà en vol, lui, ne
//! peut pas être annulé.
//!
//! Limite honnête, effacement : ce morceau ne branche
//! aucun retrait par élément côté Windows. Effacer
//! l'historique Pandia ou couper
//! `general.record_history` n'efface donc pas les
//! entrées Windows déjà ajoutées ; l'utilisateur les
//! retire par le clic droit de la Jump List ou les
//! réglages Windows. L'effacement global de tous les
//! récents de l'utilisateur (toutes applications) est
//! refusé. La visibilité de la catégorie Récents
//! dépend aussi du réglage Windows « Afficher les
//! éléments récemment ouverts » : rien n'est forcé.
//! Mode portable/surcharge : identité distincte
//! (`Pandia.PandiaNeuf.Portable`, mode de données
//! déterminé avant la pose) et aucun ajout, la
//! promesse « rien dans le profil Windows » prime sur
//! la Jump List. Si la pose de l'identité du
//! processus échoue, l'échec est mémorisé et aucun
//! ajout n'est fait (pas d'attribution à une identité
//! que la fenêtre ne porte pas).
//!
//! Hors Windows : décision pure testée, aucun appel
//! système, repli propre.

use std::time::{Duration, Instant};

/// AppUserModelID stable et unique de Pandia neuf,
/// forme `Entreprise.Produit` recommandée par
/// Microsoft (128 caractères max, sans espace). Le même
/// identifiant est posé sur le processus
/// (`SetCurrentProcessExplicitAppUserModelID`) et sur
/// les raccourcis installés (propriété shell
/// `System.AppUserModel.ID`) : c'est cette égalité qui
/// rattache fenêtre, épinglage, Jump List et récents
/// au Pandia installé. Ne jamais le changer sans
/// migration : Windows en ferait une autre application
/// (épinglages et récents orphelins).
pub const APP_USER_MODEL_ID: &str = "Pandia.PandiaNeuf";

/// AppUserModelID distinct du mode portable (et de la
/// surcharge de données test/support) : la fenêtre ne
/// partage jamais l'identité du Pandia installé, donc
/// ni son regroupement barre des tâches, ni son
/// épinglage, ni sa Jump List. Aucun ajout aux
/// Récents dans ce mode (voir en-tête du module).
pub const PORTABLE_APP_USER_MODEL_ID: &str =
    "Pandia.PandiaNeuf.Portable";

/// Identité Shell selon le mode de données, déterminé
/// avant la pose (lecture bornée du marqueur portable,
/// `settings.rs`) et avant instance unique/fenêtre :
/// profil = identité installée, portable/surcharge =
/// identité distincte. Pure et testée.
pub fn app_user_model_id_for_mode(
    mode: crate::settings::DataMode,
) -> &'static str {
    match mode {
        crate::settings::DataMode::Profile => APP_USER_MODEL_ID,
        crate::settings::DataMode::Portable
        | crate::settings::DataMode::Override => {
            PORTABLE_APP_USER_MODEL_ID
        }
    }
}

/// Ajouts aux Récents Windows autorisés ? Seulement
/// profil utilisateur ET identité du processus posée
/// avec succès : un échec de pose mémorisé interdit
/// tout ajout, même si l'attribution explicite
/// nommerait l'identifiant installé. Pure et testée.
pub fn recents_allowed(
    mode: crate::settings::DataMode,
    identity_ok: bool,
) -> bool {
    mode == crate::settings::DataMode::Profile && identity_ok
}

/// Stabilisation après `FileLoaded` avant de trancher :
/// laisse les événements `Path`/`PlaylistPos` du même
/// cycle se poser et une erreur immédiate (codec,
/// fichier disparu entre sélection et lecture) arriver,
/// comme la reprise (`resume.rs`). Une tentative qui
/// échoue dans ce délai n'ajoute rien.
pub const RECENT_SETTLE: Duration = Duration::from_millis(300);

/// Borne de longueur d'un chemin passé au Shell, en
/// caractères : au-delà, ce n'est plus un chemin réel
/// mais une donnée aberrante, refusée sans appel.
const MAX_SHELL_PATH_CHARS: usize = 32_767;

/// Forme d'AppUserModelID acceptable : 1 à 128
/// caractères, au moins un point séparant des segments
/// non vides, lettres/chiffres/point/tiret/souligné
/// seulement, jamais d'espace. Pure et testée : la
/// constante ci-dessus doit toujours la satisfaire.
pub fn valid_app_user_model_id(id: &str) -> bool {
    !id.is_empty()
        && id.chars().count() <= 128
        && id.contains('.')
        && !id.starts_with('.')
        && !id.ends_with('.')
        && !id.contains("..")
        && id.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')
        })
}

/// Pourquoi un média confirmé n'est pas ajouté aux
/// récents Windows. Codes stables, sans donnée : ils
/// peuvent être journalisés tels quels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipReason {
    /// Réglage `general.record_history` coupé.
    HistoryOff,
    /// Adresse réseau / flux / schéma non fichier.
    Stream,
    /// Liste de lecture non dépliée (`.m3u`…).
    Playlist,
    /// Pas un média connu (extension hors liste).
    NotMedia,
    /// Chemin relatif, enraciné sans lecteur, UNC
    /// incomplet ou forme non désignable sans ambiguïté.
    NotAbsolute,
    /// Vide, caractère de contrôle, trop long.
    Invalid,
    /// Même média que le dernier ajouté de la session :
    /// déjà en tête des récents, pas de martelage.
    Duplicate,
}

impl SkipReason {
    pub fn code(self) -> &'static str {
        match self {
            SkipReason::HistoryOff => "history-off",
            SkipReason::Stream => "stream",
            SkipReason::Playlist => "playlist",
            SkipReason::NotMedia => "not-media",
            SkipReason::NotAbsolute => "not-absolute",
            SkipReason::Invalid => "invalid",
            SkipReason::Duplicate => "duplicate",
        }
    }
}

/// Décision pure pour un média confirmé chargé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecentDecision {
    /// Ajouter ce chemin (forme Shell normalisée) aux
    /// récents Windows ; `key` est la clé de doublon de
    /// session à retenir.
    Add { shell_path: String, key: String },
    Skip(SkipReason),
}

/// Un schéma d'URI (`https:`, `file:`, `dvd:`…) plutôt
/// qu'un chemin Windows ? Un seul caractère avant `:`
/// est une lettre de lecteur (`D:\…`), jamais un schéma.
fn has_uri_scheme(path: &str) -> bool {
    let mut chars = path.chars();
    match (chars.next(), chars.next()) {
        (Some(first), Some(second)) if first.is_ascii_alphabetic() => {
            // `D:` lecteur ; `D:\` ou `D:/` aussi. Au-delà
            // d'un caractère avant `:`, c'est un schéma.
            if second == ':' {
                return false;
            }
            let rest: String = std::iter::once(second).chain(chars).collect();
            match rest.find(':') {
                Some(pos) => {
                    let scheme = &rest[..pos];
                    !scheme.is_empty()
                        && scheme.chars().all(|c| {
                            c.is_ascii_alphanumeric()
                                || matches!(c, '+' | '-' | '.')
                        })
                }
                None => false,
            }
        }
        _ => false,
    }
}

/// Résout lexicalement `.` et `..` en gardant la casse,
/// sans toucher au disque (un UNC muet ne doit jamais
/// bloquer le thread interface). `None` si `..` sort de
/// la racine gardée (`floor` segments intouchables :
/// lettre de lecteur, ou serveur+partage UNC).
fn resolve_segments(
    segments: &[&str],
    floor: usize,
) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for segment in segments {
        match *segment {
            "" | "." => {}
            ".." => {
                if out.len() <= floor {
                    return None;
                }
                out.pop();
            }
            other => out.push(other.to_string()),
        }
    }
    if out.len() <= floor {
        return None;
    }
    Some(out)
}

/// Composant de chemin acceptable pour le Shell ?
/// Refusés : flux alternatif NTFS (tout `:` hors la
/// lettre de lecteur, déjà retirée par l'appelant),
/// caractères interdits Windows (`< > | ? *`),
/// composant finissant par un point ou un espace
/// (Windows les tronque en silence : le récent
/// désignerait un autre fichier, ou rien), noms
/// réservés DOS/Windows (`CON`, `PRN`, `AUX`, `NUL`,
/// `COM1`–`COM9`, `LPT1`–`LPT9`, `CONIN$`,
/// `CONOUT$`, avec ou sans extension). Les segments
/// de navigation `.`/`..` sont résolus avant, pas
/// jugés ici. Pure et testée via `shell_path`.
fn valid_component(segment: &str) -> bool {
    if segment.is_empty()
        || segment.ends_with('.')
        || segment.ends_with(' ')
        || segment.chars().any(|c| {
            c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')
        })
    {
        return false;
    }
    let stem = segment
        .split('.')
        .next()
        .unwrap_or(segment)
        .to_ascii_uppercase();
    if matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return false;
    }
    let reserved_numbered = |prefix: &str| {
        stem.strip_prefix(prefix).is_some_and(|rest| {
            matches!(rest, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
        })
    };
    !reserved_numbered("COM") && !reserved_numbered("LPT")
}

/// Tous les composants résolus sont-ils valides ?
/// `skip` épargne l'en-tête UNC (serveur + partage,
/// jugés par [`valid_unc_head`] : ce ne sont pas des
/// noms de fichiers locaux), jamais le fichier ni ses
/// dossiers, noms réservés compris.
fn valid_components(resolved: &[String], skip: usize) -> bool {
    resolved[skip.min(resolved.len())..]
        .iter()
        .all(|segment| valid_component(segment))
}

/// En-tête UNC acceptable : serveur (`is_server`) ou
/// partage. Ni l'un ni l'autre n'est un nom de fichier
/// local : un serveur nommé `aux` (nom DNS/NetBIOS
/// ordinaire) ou un partage nommé `con`/`aux` (partage
/// SMB, administratif `C$` compris) désigne bien le
/// média réseau, les noms réservés DOS ne s'y
/// appliquent donc pas — contrairement aux dossiers et
/// au fichier après le partage, jugés par
/// [`valid_component`]. Restent refusés : vide,
/// contrôle, caractères interdits Windows, tout `:`
/// (port ou flux alternatif déguisé), espace dans le
/// serveur, point/espace final du partage (tronqués en
/// silence), étiquette DNS vide du serveur (point
/// final unique d'un FQDN `nas.` accepté, forme
/// Windows ordinaire). Pure et testée via `shell_path`.
fn valid_unc_head(segment: &str, is_server: bool) -> bool {
    if segment.is_empty()
        || segment.chars().any(|c| {
            c.is_control()
                || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*')
        })
    {
        return false;
    }
    if is_server {
        if segment.contains(' ') {
            return false;
        }
        // Étiquettes non vides, point final FQDN toléré.
        let host = segment.strip_suffix('.').unwrap_or(segment);
        !host.is_empty()
            && host.split('.').all(|label| !label.is_empty())
    } else {
        !segment.ends_with('.') && !segment.ends_with(' ')
    }
}

/// Forme étendue construite depuis la forme ordinaire
/// déjà résolue lexicalement (jamais le chemin
/// d'origine verbatim : aucun `..`, `.` ou `/` ne
/// survit dans la forme rendue).
fn extended_form(normalized: &str) -> String {
    match normalized.strip_prefix(r"\\") {
        // `\\serveur\partage\…` -> `\\?\UNC\serveur\partage\…`
        Some(rest) => format!(r"\\?\UNC\{rest}"),
        None => format!(r"\\?\{normalized}"),
    }
}

/// Forme Shell d'un chemin absolu, ou la raison du
/// refus. Gère Unicode (inchangé), UNC
/// (`\\serveur\partage\…`, forme `//` comprise, média
/// réseau local/NAS gardé comme dans l'historique
/// Pandia) et préfixes étendus (`\\?\D:\…`,
/// `\\?\UNC\…` ramenés à la forme ordinaire que le
/// Shell affiche). Chemin ordinaire de plus de 260
/// caractères, ou forme étendue d'origine au-delà de
/// 248 : forme étendue reconstruite depuis le chemin
/// résolu lexicalement, pour rester ouvrable sans
/// jamais rendre un `..` verbatim. Refusés :
/// namespace device (`\\.\…`, `\\?\GLOBALROOT\…` et
/// tout préfixe étendu ni lecteur ni UNC), flux
/// alternatifs (`fichier.mkv:flux`), composants à
/// point/espace final, noms réservés, caractères
/// interdits. Séparateurs normalisés en `\`, casse
/// d'origine gardée. Aucune E/S disque.
pub fn shell_path(path: &str) -> Result<String, SkipReason> {
    // Espace/point final du chemin entier : composant
    // final fautif, refusé avant tout trim qui le
    // masquerait (le trim ne sert qu'aux blancs de
    // tête éventuels de l'appelant).
    if path.ends_with(' ') || path.ends_with('.') {
        // `..` final de navigation reste jugé par la
        // résolution ci-dessous (il ne désigne pas un
        // fichier : refusé là, pas ici).
        let trimmed = path.trim_end();
        if !trimmed.ends_with(r"\..") && !trimmed.ends_with("/..") {
            return Err(SkipReason::Invalid);
        }
    }
    let path = path.trim();
    if path.is_empty()
        || path.chars().count() > MAX_SHELL_PATH_CHARS
        || path.chars().any(|c| c.is_control() || c == '"')
    {
        return Err(SkipReason::Invalid);
    }
    if crate::launch::is_stream_url(path) || has_uri_scheme(path) {
        return Err(SkipReason::Stream);
    }
    // Namespace device : jamais un média, jamais un
    // récent (`\\.\PhysicalDrive0`, `\\.\C:\…`).
    let lowered = path.replace('/', "\\").to_ascii_lowercase();
    if lowered.starts_with(r"\\.\") {
        return Err(SkipReason::Invalid);
    }
    // Préfixe étendu : déballer pour classer, décider
    // ensuite de la forme rendue selon la longueur.
    // Tout corps étendu ni `UNC\…` ni lecteur
    // (`GLOBALROOT`, `Volume{…}`, device…) tombe dans
    // le refus final : pas un chemin de fichier Shell.
    let (extended, body) = match path.strip_prefix(r"\\?\") {
        Some(rest) => (true, rest),
        None => (false, path),
    };
    let unc_rest = if extended
        && body
            .get(..4)
            .is_some_and(|head| {
                head.eq_ignore_ascii_case("UNC\\")
                    || head.eq_ignore_ascii_case("UNC/")
            }) {
        Some(&body[4..])
    } else {
        None
    };
    let normalized: String = if let Some(rest) = unc_rest {
        // `\\?\UNC\serveur\partage\fichier` = UNC ordinaire.
        unc_shell_path(rest)?
    } else if !extended
        && (body.starts_with(r"\\") || body.starts_with("//"))
    {
        unc_shell_path(&body[2..])?
    } else if crate::launch::drive_letter_root(body).is_some() {
        let letter = body.chars().next().unwrap().to_ascii_uppercase();
        let rest = &body[2..];
        let segments: Vec<&str> = rest.split(['\\', '/']).collect();
        let resolved = resolve_segments(&segments, 0)
            .ok_or(SkipReason::NotAbsolute)?;
        if !valid_components(&resolved, 0) {
            return Err(SkipReason::Invalid);
        }
        format!("{letter}:\\{}", resolved.join("\\"))
    } else {
        return Err(SkipReason::NotAbsolute);
    };
    // Très long : forme étendue reconstruite depuis le
    // chemin résolu (voir en-tête). Seuil 260 pour un
    // chemin ordinaire d'origine, 248 gardé pour une
    // forme étendue d'origine (limite historique des
    // raccourcis Shell).
    let len = normalized.chars().count();
    if len > 260 || (extended && len > 248) {
        return Ok(extended_form(&normalized));
    }
    Ok(normalized)
}

fn unc_shell_path(rest: &str) -> Result<String, SkipReason> {
    let segments: Vec<&str> = rest.split(['\\', '/']).collect();
    // Serveur + partage intouchables, au moins un fichier.
    let resolved =
        resolve_segments(&segments, 2).ok_or(SkipReason::NotAbsolute)?;
    if resolved[0].is_empty() || resolved[1].is_empty() {
        return Err(SkipReason::NotAbsolute);
    }
    // Serveur/partage : exemption noms réservés (voir
    // valid_unc_head), mais ni `:` ni forme tronquée ;
    // dossiers et fichier après le partage : validation
    // complète, noms réservés compris.
    if !valid_unc_head(&resolved[0], true)
        || !valid_unc_head(&resolved[1], false)
        || !valid_components(&resolved, 2)
    {
        return Err(SkipReason::Invalid);
    }
    Ok(format!(r"\\{}", resolved.join("\\")))
}

/// Décision complète, pure : réglage d'abord (vie
/// privée avant tout examen du chemin), liste non
/// dépliée et média connu ensuite, forme Shell enfin,
/// doublon de session en dernier (un même film rejoué
/// après un autre doit remonter en tête : seul le
/// doublon consécutif est sauté). `last_key` est la clé
/// du dernier ajout de la session, `None` au départ.
pub fn decide(
    path: &str,
    record_history: bool,
    last_key: Option<&str>,
) -> RecentDecision {
    if !record_history {
        return RecentDecision::Skip(SkipReason::HistoryOff);
    }
    let trimmed = path.trim();
    if crate::launch::is_playlist_path(std::path::Path::new(trimmed))
        && !crate::launch::is_stream_url(trimmed)
    {
        return RecentDecision::Skip(SkipReason::Playlist);
    }
    let shell = match shell_path(path) {
        Ok(shell) => shell,
        Err(reason) => return RecentDecision::Skip(reason),
    };
    if !crate::launch::is_media_path(std::path::Path::new(&shell)) {
        return RecentDecision::Skip(SkipReason::NotMedia);
    }
    let key = crate::launch::dedup_key(&shell);
    if last_key == Some(key.as_str()) {
        return RecentDecision::Skip(SkipReason::Duplicate);
    }
    RecentDecision::Add { shell_path: shell, key }
}

/// Travail d'ajout Shell prêt à partir sur le worker
/// borné : chemin validé et clé de doublon de session.
/// La clé n'est marquée dans le tracker qu'au retour
/// de succès ([`RecentTracker::on_recent_finished`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecentJob {
    pub shell_path: String,
    pub key: String,
}

/// Suivi de session des récents Windows : confirmation
/// différée d'un chargement, anti-martelage et gate du
/// worker borné (un ajout en vol, un seul en file, le
/// dernier confirmé). Aucune E/S ici ; l'appelant
/// dispatche le travail rendu par
/// [`RecentTracker::poll`] via [`dispatch_recent_job`]
/// et draine les retours via
/// [`drain_recent_completions`].
#[derive(Debug)]
pub struct RecentTracker {
    /// Faux en mode portable/surcharge : les Récents
    /// Windows vivent dans le profil de l'hôte, y écrire
    /// trahirait la promesse portable.
    shell_allowed: bool,
    /// Chargement confirmé en attente de stabilisation :
    /// identité du média courant au `FileLoaded` et
    /// instant du chargement.
    pending: Option<(String, Instant)>,
    /// Clé du dernier média réellement ajouté cette
    /// session (PIDL créé, appel Shell fait) : marquée
    /// au retour du worker, jamais à l'envoi.
    last_key: Option<String>,
    /// Clé de l'ajout en vol sur le worker (un seul).
    in_flight_key: Option<String>,
    /// Dernier média confirmé pendant qu'un ajout est
    /// en vol : il remplace toute attente précédente
    /// (file bornée à un, ordre des récents = ordre
    /// d'achèvement, pas de rafale périmée).
    queued: Option<RecentJob>,
}

impl RecentTracker {
    /// Profil utilisateur habituel : récents autorisés
    /// (sous réserve du réglage historique).
    pub fn new() -> Self {
        Self::with_shell_allowed(true)
    }

    pub fn with_shell_allowed(shell_allowed: bool) -> Self {
        Self {
            shell_allowed,
            pending: None,
            last_key: None,
            in_flight_key: None,
            queued: None,
        }
    }

    /// Un média vient d'être chargé (`FileLoaded`
    /// libmpv) : armer la confirmation sur l'identité
    /// courante. Un chargement suivant remplace
    /// l'attente (saut rapide d'épisode : seul le média
    /// resté à l'écran compte, pas de rafale de récents).
    pub fn on_file_loaded(&mut self, current_path: &str, now: Instant) {
        self.pending = Some((current_path.to_string(), now));
    }

    /// Erreur de lecture ou fermeture : l'attente ne doit
    /// jamais ajouter un média qui n'a pas tenu.
    pub fn on_error(&mut self) {
        self.pending = None;
    }

    /// Tranche l'attente stabilisée. Rend le travail
    /// Shell à dispatcher, une seule fois, seulement si
    /// le média courant est toujours celui chargé
    /// (comparaison façon Windows), qu'un média est
    /// toujours ouvert et que la décision pure accepte.
    /// Identité changée ou média fermé : attente jetée,
    /// rien ajouté. Réglage coupé au moment de trancher :
    /// rien ajouté, et le doublon de session n'est pas
    /// marqué (réactiver l'historique puis rejouer le
    /// film l'ajoutera). Worker déjà occupé (NAS pendu) :
    /// le média confirmé devient l'unique attente en
    /// file, remplaçant la précédente, et rien n'est
    /// rendu ; doublon contre le dernier ajouté, l'en
    /// vol ou l'attente en file : sauté. La clé n'est
    /// pas marquée ici, seulement au retour de succès
    /// du worker.
    pub fn poll(
        &mut self,
        current_path: &str,
        has_media: bool,
        record_history: bool,
        now: Instant,
    ) -> Option<RecentJob> {
        let (armed_path, loaded_at) = self.pending.as_ref()?;
        if now.duration_since(*loaded_at) < RECENT_SETTLE {
            return None;
        }
        let armed_path = armed_path.clone();
        self.pending = None;
        if !self.shell_allowed
            || !has_media
            || crate::launch::dedup_key(current_path)
                != crate::launch::dedup_key(&armed_path)
        {
            return None;
        }
        match decide(&armed_path, record_history, self.last_key.as_deref())
        {
            RecentDecision::Add { shell_path, key } => {
                if self.in_flight_key.as_deref() == Some(key.as_str())
                    || self
                        .queued
                        .as_ref()
                        .is_some_and(|job| job.key == key)
                {
                    return None;
                }
                let job = RecentJob { shell_path, key };
                if self.in_flight_key.is_some() {
                    // File bornée à un : le dernier
                    // confirmé remplace l'attente.
                    self.queued = Some(job);
                    None
                } else {
                    self.in_flight_key = Some(job.key.clone());
                    Some(job)
                }
            }
            RecentDecision::Skip(_) => None,
        }
    }

    /// Retour du worker (ou échec de spawn, traité
    /// comme un échec d'ajout) : libère l'en vol, marque
    /// la clé de doublon seulement en cas de succès
    /// (PIDL créé et appel Shell fait), puis rend
    /// l'attente en file à dispatcher, devenue en vol.
    /// Retour périmé (clé inconnue) : ignoré. Échec :
    /// clé non marquée, rejouer le film retentera.
    pub fn on_recent_finished(
        &mut self,
        key: &str,
        success: bool,
    ) -> Option<RecentJob> {
        if self.in_flight_key.as_deref() != Some(key) {
            return None;
        }
        self.in_flight_key = None;
        if success {
            self.last_key = Some(key.to_string());
        }
        let next = self.queued.take()?;
        if self.last_key.as_deref() == Some(next.key.as_str()) {
            return None;
        }
        self.in_flight_key = Some(next.key.clone());
        Some(next)
    }

    /// Historique coupé pendant qu'un ajout attend en
    /// file : l'attente est jetée (l'appel déjà en vol
    /// ne peut pas être annulé, dit dans l'en-tête).
    pub fn cancel_queued(&mut self) {
        self.queued = None;
    }
}

/// État mémorisé de la pose d'identité du processus.
/// Un seul appel par processus : le premier verdict
/// fait foi pour toute la session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
enum IdentityState {
    /// Pas encore posée (ou hors Windows).
    Unset,
    /// Identité installée posée : ajouts autorisés
    /// (sous réserve du mode et du réglage).
    ProfileOk,
    /// Identité portable posée : aucun ajout, jamais.
    PortableOk,
    /// Pose refusée par Windows : aucun ajout, jamais
    /// (pas d'attribution à une identité que la
    /// fenêtre ne porte pas).
    Failed,
}

/// Verdict pur : cet état autorise-t-il un ajout aux
/// Récents ? Testé hors Windows aussi.
#[cfg_attr(not(windows), allow(dead_code))]
fn identity_allows_recents(state: IdentityState) -> bool {
    state == IdentityState::ProfileOk
}

#[cfg(windows)]
static IDENTITY_STATE: std::sync::OnceLock<IdentityState> =
    std::sync::OnceLock::new();

#[cfg(windows)]
fn identity_state() -> IdentityState {
    IDENTITY_STATE
        .get()
        .copied()
        .unwrap_or(IdentityState::Unset)
}

/// Pose l'AppUserModelID du processus selon le mode
/// de données (déterminé par l'appelant avant instance
/// unique et toute fenêtre : lecture bornée du
/// marqueur portable, aucune E/S d'interface). Profil :
/// identité installée, celle des raccourcis, qui
/// groupe la fenêtre et rattache Jump List/récents au
/// Pandia installé. Portable/surcharge : identité
/// distincte, aucun partage avec l'installé. Rend le
/// succès, mémorisé : échec non bloquant pour la
/// lecture (journalisé sans donnée), mais il interdit
/// tout ajout aux Récents pour la session
/// ([`recents_allowed`], revérifié dans
/// [`add_to_recent_docs`]). Un seul appel par
/// processus ; un second rend le verdict mémorisé.
/// Hors Windows : rien, rend `false`.
pub fn set_app_user_model_id(
    mode: crate::settings::DataMode,
) -> bool {
    #[cfg(windows)]
    {
        // Une seule pose par processus, verdict mémorisé
        // (échec compris) : un second appel rend le
        // même verdict sans reposer l'identité.
        let state = *IDENTITY_STATE.get_or_init(|| {
            let id = app_user_model_id_for_mode(mode);
            let wide: Vec<u16> =
                id.encode_utf16().chain(std::iter::once(0)).collect();
            // Sûr : chaîne UTF-16 terminée par NUL,
            // vivante pendant l'appel ; l'API copie
            // l'identifiant.
            let hr = unsafe {
                SetCurrentProcessExplicitAppUserModelID(
                    wide.as_ptr(),
                )
            };
            if hr < 0 {
                eprintln!(
                    "[pandia-neuf] identite Shell refusee ({hr:#010x}) : Jump List degradee, aucun recent ajoute, lecture inchangee"
                );
                IdentityState::Failed
            } else if mode == crate::settings::DataMode::Profile {
                IdentityState::ProfileOk
            } else {
                IdentityState::PortableOk
            }
        });
        matches!(
            state,
            IdentityState::ProfileOk | IdentityState::PortableOk
        )
    }
    #[cfg(not(windows))]
    {
        let _ = mode;
        false
    }
}

/// Retour du worker vers le thread interface :
/// (clé de doublon, succès = PIDL créé et appel Shell
/// fait). Canal non borné en apparence, borné en fait
/// par le gate : un seul ajout en vol, donc au plus un
/// retour non drainé par ajout dispatché.
pub type RecentCompletion = (String, bool);

/// Dispatche un travail rendu par le tracker sur le
/// worker borné, hors thread interface : un NAS pendu
/// dans `ILCreateFromPathW` ne gèle jamais l'UI, et le
/// gate du tracker garantit un seul worker à la fois.
/// Échec de spawn (ou identité Shell absente/portable/
/// refusée, revérifiée avant spawn) : aucun ajout, pas
/// de crash, le tracker libère l'en vol sans marquer
/// la clé et l'attente en file part à son tour.
pub fn dispatch_recent_job(
    tracker: &mut RecentTracker,
    job: RecentJob,
    done: &std::sync::mpsc::Sender<RecentCompletion>,
) {
    let mut job = job;
    loop {
        if spawn_recent_worker(job.clone(), done.clone()) {
            return;
        }
        eprintln!(
            "[pandia-neuf] recent Windows non ajoute : worker Shell non demarre"
        );
        match tracker.on_recent_finished(&job.key, false) {
            Some(next) => job = next,
            None => return,
        }
    }
}

/// Draine les retours du worker (thread interface) :
/// marque les clés réussies, libère les échecs sans
/// marquer, dispatche l'attente en file. À appeler à
/// chaque tick d'interface ; aucun blocage
/// (`try_recv`).
pub fn drain_recent_completions(
    tracker: &mut RecentTracker,
    done_rx: &std::sync::mpsc::Receiver<RecentCompletion>,
    done_tx: &std::sync::mpsc::Sender<RecentCompletion>,
) {
    while let Ok((key, success)) = done_rx.try_recv() {
        if let Some(next) = tracker.on_recent_finished(&key, success) {
            dispatch_recent_job(tracker, next, done_tx);
        }
    }
}

/// Spawn du worker Shell. Faux = aucun ajout (échec de
/// spawn ou identité non autorisée), jamais de panique.
/// Hors Windows : faux, repli propre.
fn spawn_recent_worker(
    job: RecentJob,
    done: std::sync::mpsc::Sender<RecentCompletion>,
) -> bool {
    #[cfg(windows)]
    {
        if !identity_allows_recents(identity_state()) {
            eprintln!(
                "[pandia-neuf] recent Windows non ajoute : identite Shell absente, portable ou refusee"
            );
            return false;
        }
        std::thread::Builder::new()
            .name("pandia-recents-shell".to_string())
            .spawn(move || {
                let success = add_to_recent_docs(&job.shell_path);
                // Récepteur parti (fermeture) : retour
                // jeté, le worker détaché ne bloque pas
                // la sortie du processus.
                let _ = done.send((job.key, success));
            })
            .is_ok()
    }
    #[cfg(not(windows))]
    {
        let _ = (job, done);
        false
    }
}

/// Ajoute un média confirmé aux Récents Windows en
/// attribution explicite à Pandia installé, sur le
/// worker borné (jamais le thread interface) :
/// `SHAddToRecentDocs(SHARD_APPIDINFOIDLIST,
/// SHARDAPPIDINFOIDLIST { pidl, pszAppID })`, PIDL
/// absolu construit par `ILCreateFromPathW` puis
/// libéré par `ILFree`. Jamais `SHARD_PATHW` seul :
/// le Shell attribuerait selon l'association du type,
/// pas forcément à Pandia. Effet documenté par
/// Microsoft : listes Récents/Fréquents de la Jump
/// List associée mises à jour ET raccourci ajouté au
/// dossier Récents de l'utilisateur (seules les
/// variantes lien y échappent). Le chemin vient de
/// [`RecentTracker::poll`] (déjà validé : absolu,
/// média, historique activé, mode profil) ; gardes
/// revérifiées ici : identité installée posée avec
/// succès exigée, échec PIDL = aucun ajout. COM
/// initialisé en STA sur ce worker avant les API
/// Shell (objets COM du namespace Shell ;
/// `CoInitializeEx` par thread utilisant COM, doc
/// Microsoft), équilibré par `CoUninitialize` ;
/// échec d'initialisation = aucun appel Shell. Rend
/// vrai seulement si le PIDL a été créé et l'appel
/// fait : c'est ce retour qui marque la clé de
/// doublon dans le tracker. L'API ne rend aucun
/// statut : un refus du Shell (réglage Windows coupé,
/// politique) est silencieux par construction, dit
/// ici plutôt que masqué. Jamais de chemin dans le
/// journal. Hors Windows : faux.
#[cfg_attr(not(windows), allow(dead_code))]
fn add_to_recent_docs(shell_path: &str) -> bool {
    #[cfg(windows)]
    {
        if !identity_allows_recents(identity_state()) {
            eprintln!(
                "[pandia-neuf] recent Windows non ajoute : identite Shell absente, portable ou refusee"
            );
            return false;
        }
        // Sûr : thread worker dédié, jamais initialisé
        // COM avant ; STA + DISABLE_OLE1DDE, modèle
        // recommandé pour le namespace Shell.
        let hr = unsafe {
            CoInitializeEx(
                std::ptr::null_mut(),
                COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
            )
        };
        if hr < 0 {
            eprintln!(
                "[pandia-neuf] recent Windows non ajoute : COM refuse sur le worker ({hr:#010x})"
            );
            return false;
        }
        let success = add_to_recent_docs_com(shell_path);
        // Sûr : équilibre le CoInitializeEx réussi
        // ci-dessus (S_OK ou S_FALSE), avant la fin du
        // thread, comme l'exige Microsoft.
        unsafe { CoUninitialize() };
        success
    }
    #[cfg(not(windows))]
    {
        let _ = shell_path;
        false
    }
}

/// Corps Shell, COM déjà initialisé sur le worker.
#[cfg(windows)]
fn add_to_recent_docs_com(shell_path: &str) -> bool {
    {
        let wide_path: Vec<u16> = shell_path
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let wide_id: Vec<u16> = APP_USER_MODEL_ID
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // Sûr : chaîne UTF-16 terminée par NUL, vivante
        // pendant l'appel ; le PIDL rendu nous
        // appartient et est libéré par ILFree ci-dessous
        // dans tous les cas.
        let pidl = unsafe { ILCreateFromPathW(wide_path.as_ptr()) };
        if pidl.is_null() {
            eprintln!(
                "[pandia-neuf] recent Windows non ajoute : PIDL refuse par le Shell"
            );
            return false;
        }
        let info = ShardAppIdInfoIdList {
            pidl,
            psz_app_id: wide_id.as_ptr(),
        };
        // Sûr : structure repr(C) conforme à
        // SHARDAPPIDINFOIDLIST (shlobj_core.h), PIDL
        // absolu et chaîne AppID vivants pendant
        // l'appel ; le Shell copie ce qu'il garde.
        unsafe {
            SHAddToRecentDocs(
                SHARD_APPIDINFOIDLIST,
                &info as *const ShardAppIdInfoIdList
                    as *const std::ffi::c_void,
            );
            ILFree(pidl);
        }
        // PIDL créé et appel fait : seul ce succès
        // marque la clé de doublon dans le tracker.
        true
    }
}

/// `COINIT_APARTMENTTHREADED` (objbase.h) : STA, modèle
/// du namespace Shell sur le worker dédié.
#[cfg(windows)]
const COINIT_APARTMENTTHREADED: u32 = 0x2;
/// `COINIT_DISABLE_OLE1DDE` (objbase.h), recommandé
/// avec l'initialisation COM.
#[cfg(windows)]
const COINIT_DISABLE_OLE1DDE: u32 = 0x4;

/// `SHARD_APPIDINFOIDLIST` (shlobj_core.h) : énumération
/// `SHARD` de Microsoft, ordre documenté
/// `SHARD_PIDL` (1, valeur historique),
/// `SHARD_PATHA` (2), `SHARD_PATHW` (3),
/// `SHARD_APPIDINFO` (4), `SHARD_APPIDINFOIDLIST` (5).
#[cfg(windows)]
const SHARD_APPIDINFOIDLIST: u32 = 5;

/// `SHARDAPPIDINFOIDLIST` (shlobj_core.h) : PIDL
/// absolu de l'élément + AppUserModelID associé.
#[cfg(windows)]
#[repr(C)]
struct ShardAppIdInfoIdList {
    pidl: *const std::ffi::c_void,
    psz_app_id: *const u16,
}

#[cfg(windows)]
#[cfg_attr(target_env = "msvc", link(name = "shell32", kind = "raw-dylib"))]
#[cfg_attr(not(target_env = "msvc"), link(name = "shell32"))]
extern "system" {
    fn SetCurrentProcessExplicitAppUserModelID(
        app_id: *const u16,
    ) -> i32;
    fn SHAddToRecentDocs(
        flags: u32,
        item: *const std::ffi::c_void,
    );
    fn ILCreateFromPathW(
        path: *const u16,
    ) -> *const std::ffi::c_void;
    fn ILFree(pidl: *const std::ffi::c_void);
}

#[cfg(windows)]
#[cfg_attr(target_env = "msvc", link(name = "ole32", kind = "raw-dylib"))]
#[cfg_attr(not(target_env = "msvc"), link(name = "ole32"))]
extern "system" {
    fn CoInitializeEx(
        reserved: *mut std::ffi::c_void,
        co_init: u32,
    ) -> i32;
    fn CoUninitialize();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add_path(decision: RecentDecision) -> String {
        match decision {
            RecentDecision::Add { shell_path, .. } => shell_path,
            other => panic!("ajout attendu, reçu {other:?}"),
        }
    }

    #[test]
    fn identifiant_stable_et_valide() {
        assert_eq!(APP_USER_MODEL_ID, "Pandia.PandiaNeuf");
        assert!(valid_app_user_model_id(APP_USER_MODEL_ID));
        assert!(valid_app_user_model_id("Entreprise.Produit.SousProduit"));
        for bad in [
            "",
            "SansPoint",
            ".Produit",
            "Entreprise.",
            "Entreprise..Produit",
            "Entreprise Produit.Test",
            "Entreprise/Produit.Test",
        ] {
            assert!(!valid_app_user_model_id(bad), "{bad}");
        }
        assert!(!valid_app_user_model_id(&format!(
            "A.{}",
            "b".repeat(200)
        )));
    }

    #[test]
    fn media_local_confirme_ajoute_forme_shell() {
        assert_eq!(
            add_path(decide(r"D:\Films\Clayface.mkv", true, None)),
            r"D:\Films\Clayface.mkv"
        );
        // Séparateurs et casse de lecteur normalisés,
        // casse du chemin gardée, Unicode intact.
        assert_eq!(
            add_path(decide("d:/Films/Épisode 1 — été.MKV", true, None)),
            r"D:\Films\Épisode 1 — été.MKV"
        );
        // Segments . et .. résolus lexicalement.
        assert_eq!(
            add_path(decide(r"D:\Films\.\saison\..\ep1.mp4", true, None)),
            r"D:\Films\ep1.mp4"
        );
        // .3gp aussi : type enregistré dans les
        // associations/SupportedTypes, donc récent
        // alimenté comme les autres vidéos.
        assert_eq!(
            add_path(decide(r"D:\Films\clip.3gp", true, None)),
            r"D:\Films\clip.3gp"
        );
        // Audio aussi : les récents IINA ne sont pas que vidéo.
        assert_eq!(
            add_path(decide(r"C:\Musique\zelda.mp3", true, None)),
            r"C:\Musique\zelda.mp3"
        );
    }

    #[test]
    fn unc_et_etendus() {
        assert_eq!(
            add_path(decide(r"\\nas\films\ep1.mkv", true, None)),
            r"\\nas\films\ep1.mkv"
        );
        assert_eq!(
            add_path(decide("//nas/films/ep1.mkv", true, None)),
            r"\\nas\films\ep1.mkv"
        );
        assert_eq!(
            add_path(decide(r"\\?\D:\Films\ep1.mkv", true, None)),
            r"D:\Films\ep1.mkv"
        );
        assert_eq!(
            add_path(decide(r"\\?\UNC\nas\films\ep1.mkv", true, None)),
            r"\\nas\films\ep1.mkv"
        );
        assert_eq!(
            add_path(decide(r"\\?\unc\nas\films\ep1.mkv", true, None)),
            r"\\nas\films\ep1.mkv"
        );
        // UNC incomplet ou sortie du partage : refusés.
        for bad in [
            r"\\nas",
            r"\\nas\films",
            r"\\nas\films\..\ep1.mkv",
            r"D:\..\ep1.mkv",
        ] {
            assert_eq!(
                decide(bad, true, None),
                RecentDecision::Skip(SkipReason::NotAbsolute),
                "{bad}"
            );
        }
        // Chemin étendu très long : préfixe gardé.
        let long = format!(r"\\?\D:\{}\ep1.mkv", "dossier\\".repeat(40));
        assert!(add_path(decide(&long, true, None)).starts_with(r"\\?\"));
    }

    #[test]
    fn vie_privee_et_types_refuses() {
        // Historique coupé : rien, même un film local, et
        // le réglage tranche avant tout examen du chemin.
        assert_eq!(
            decide(r"D:\Films\ep1.mkv", false, None),
            RecentDecision::Skip(SkipReason::HistoryOff)
        );
        assert_eq!(
            decide("https://exemple.test/ep1.mkv", false, None),
            RecentDecision::Skip(SkipReason::HistoryOff)
        );
        // Flux, adresses et schémas non fichier : jamais.
        for stream in [
            "https://exemple.test/ep1.mkv",
            "http://exemple.test/ep1.mp3",
            "rtsp://camera/flux",
            "file:///D:/Films/ep1.mkv",
            "dvd://D:",
        ] {
            assert_eq!(
                decide(stream, true, None),
                RecentDecision::Skip(SkipReason::Stream),
                "{stream}"
            );
        }
        // Liste non dépliée : ses médias dépliés, eux,
        // passeront un par un quand ils chargeront.
        for list in [r"D:\listes\soiree.m3u", r"D:\listes\soiree.M3U8", r"D:\listes\soiree.pls"] {
            assert_eq!(
                decide(list, true, None),
                RecentDecision::Skip(SkipReason::Playlist),
                "{list}"
            );
        }
        // Ni média ni chemin désignable sans ambiguïté.
        assert_eq!(
            decide(r"D:\Films\notes.txt", true, None),
            RecentDecision::Skip(SkipReason::NotMedia)
        );
        assert_eq!(
            decide(r"D:\Films\sous-titres.srt", true, None),
            RecentDecision::Skip(SkipReason::NotMedia)
        );
        for relative in ["ep1.mkv", r".\ep1.mkv", r"\Films\ep1.mkv", "D:ep1.mkv"] {
            assert_eq!(
                decide(relative, true, None),
                RecentDecision::Skip(SkipReason::NotAbsolute),
                "{relative}"
            );
        }
        assert_eq!(
            decide("  ", true, None),
            RecentDecision::Skip(SkipReason::Invalid)
        );
        assert_eq!(
            decide("D:\\Films\\ep1\u{0}.mkv", true, None),
            RecentDecision::Skip(SkipReason::Invalid)
        );
    }

    #[test]
    fn doublon_consecutif_seulement() {
        let first = decide(r"D:\Films\A.mkv", true, None);
        let key = match &first {
            RecentDecision::Add { key, .. } => key.clone(),
            other => panic!("{other:?}"),
        };
        // Même film, casse/séparateurs différents : doublon.
        assert_eq!(
            decide("d:/films/a.MKV", true, Some(&key)),
            RecentDecision::Skip(SkipReason::Duplicate)
        );
        // Autre film : ajouté, et A rejoué ensuite remonte.
        let other = decide(r"D:\Films\B.mkv", true, Some(&key));
        let other_key = match &other {
            RecentDecision::Add { key, .. } => key.clone(),
            other => panic!("{other:?}"),
        };
        assert!(matches!(
            decide(r"D:\Films\A.mkv", true, Some(&other_key)),
            RecentDecision::Add { .. }
        ));
    }

    #[test]
    fn confirmation_stabilisee_identite_et_erreurs() {
        let t = Instant::now();
        let mut tracker = RecentTracker::new();
        // Simple tentative sans FileLoaded : rien.
        assert_eq!(tracker.poll(r"D:\Films\A.mkv", true, true, t), None);
        tracker.on_file_loaded(r"D:\Films\A.mkv", t);
        // Stabilisation en cours : rien encore.
        assert_eq!(
            tracker.poll(
                r"D:\Films\A.mkv",
                true,
                true,
                t + RECENT_SETTLE - Duration::from_millis(1)
            ),
            None
        );
        // Confirmé, même identité (casse libre) : un
        // travail dispatché, clé marquée au retour de
        // succès du worker seulement.
        let job = tracker
            .poll("d:/films/a.MKV", true, true, t + RECENT_SETTLE)
            .expect("travail récent attendu");
        assert_eq!(job.shell_path, r"D:\Films\A.mkv");
        assert_eq!(tracker.on_recent_finished(&job.key, true), None);
        // Une seule fois : l'attente est consommée.
        assert_eq!(
            tracker.poll(r"D:\Films\A.mkv", true, true, t + Duration::from_secs(5)),
            None
        );
        // Relecture du même film (boucle) : doublon sauté.
        tracker.on_file_loaded(r"D:\Films\A.mkv", t + Duration::from_secs(6));
        assert_eq!(
            tracker.poll(
                r"D:\Films\A.mkv",
                true,
                true,
                t + Duration::from_secs(7)
            ),
            None
        );
        // Épisode suivant chargé puis erreur : rien.
        tracker.on_file_loaded(r"D:\Films\B.mkv", t + Duration::from_secs(8));
        tracker.on_error();
        assert_eq!(
            tracker.poll(
                r"D:\Films\B.mkv",
                true,
                true,
                t + Duration::from_secs(9)
            ),
            None
        );
        // Identité changée pendant la stabilisation
        // (saut rapide) : l'ancien n'est pas ajouté.
        tracker.on_file_loaded(r"D:\Films\B.mkv", t + Duration::from_secs(10));
        assert_eq!(
            tracker.poll(
                r"D:\Films\C.mkv",
                true,
                true,
                t + Duration::from_secs(11)
            ),
            None
        );
        // Média fermé pendant la stabilisation : rien.
        tracker.on_file_loaded(r"D:\Films\C.mkv", t + Duration::from_secs(12));
        assert_eq!(
            tracker.poll(
                r"D:\Films\C.mkv",
                false,
                true,
                t + Duration::from_secs(13)
            ),
            None
        );
        // Historique coupé à la décision : rien, et le
        // doublon n'est pas marqué — réactivé puis rejoué,
        // le film s'ajoute.
        tracker.on_file_loaded(r"D:\Films\C.mkv", t + Duration::from_secs(14));
        assert_eq!(
            tracker.poll(
                r"D:\Films\C.mkv",
                true,
                false,
                t + Duration::from_secs(15)
            ),
            None
        );
        tracker.on_file_loaded(r"D:\Films\C.mkv", t + Duration::from_secs(16));
        let job = tracker
            .poll(
                r"D:\Films\C.mkv",
                true,
                true,
                t + Duration::from_secs(17)
            )
            .expect("travail récent attendu");
        assert_eq!(job.shell_path, r"D:\Films\C.mkv");
        assert_eq!(tracker.on_recent_finished(&job.key, true), None);
    }

    #[test]
    fn worker_borne_un_en_vol_dernier_en_file() {
        // Gate pur : un ajout en vol (NAS pendu), le
        // dernier confirmé seul en file, doublons contre
        // en vol/file/dernier ajouté sautés, ordre
        // d'achèvement, échec sans marquage.
        let t = Instant::now();
        let mut tracker = RecentTracker::new();
        let confirm = |tracker: &mut RecentTracker,
                           path: &str,
                           at: u64| {
            tracker.on_file_loaded(path, t + Duration::from_secs(at));
            tracker.poll(
                path,
                true,
                true,
                t + Duration::from_secs(at + 1),
            )
        };
        // A part en vol.
        let a = confirm(&mut tracker, r"D:\Films\A.mkv", 0)
            .expect("A dispatché");
        // B confirmé pendant le vol : en file, rien rendu.
        assert_eq!(confirm(&mut tracker, r"D:\Films\B.mkv", 2), None);
        // C remplace B en file (bornée à un, dernier seul).
        assert_eq!(confirm(&mut tracker, r"D:\Films\C.mkv", 4), None);
        // Rejouer A (en vol) ou C (en file) : doublons.
        assert_eq!(confirm(&mut tracker, r"D:\Films\A.mkv", 6), None);
        assert_eq!(confirm(&mut tracker, r"D:\Films\C.mkv", 8), None);
        // Retour périmé ignoré, en vol intact.
        assert_eq!(
            tracker.on_recent_finished("cle-inconnue", true),
            None
        );
        // A réussit : C (pas B) part à son tour.
        let c = tracker
            .on_recent_finished(&a.key, true)
            .expect("C libéré après A");
        assert_eq!(c.shell_path, r"D:\Films\C.mkv");
        // B, jamais ajouté, peut repartir en file.
        assert_eq!(confirm(&mut tracker, r"D:\Films\B.mkv", 10), None);
        // C échoue (PIDL refusé/spawn raté) : clé non
        // marquée, B libéré quand même.
        let b = tracker
            .on_recent_finished(&c.key, false)
            .expect("B libéré après échec de C");
        assert_eq!(b.shell_path, r"D:\Films\B.mkv");
        assert_eq!(tracker.on_recent_finished(&b.key, true), None);
        // C rejoué après échec : retenté, pas doublon.
        let c2 = confirm(&mut tracker, r"D:\Films\C.mkv", 12)
            .expect("C retenté après échec");
        // Historique coupé : attente en file jetée.
        assert_eq!(confirm(&mut tracker, r"D:\Films\D.mkv", 14), None);
        tracker.cancel_queued();
        assert_eq!(tracker.on_recent_finished(&c2.key, true), None);
        // D rejoué après annulation : dispatché.
        let d = confirm(&mut tracker, r"D:\Films\D.mkv", 16)
            .expect("D dispatché après annulation de file");
        assert_eq!(tracker.on_recent_finished(&d.key, true), None);
        // Dernier ajouté = D : doublon consécutif sauté,
        // A rejoué ensuite remonte.
        assert_eq!(confirm(&mut tracker, r"D:\Films\D.mkv", 18), None);
        assert!(confirm(&mut tracker, r"D:\Films\A.mkv", 20).is_some());
    }

    #[test]
    fn portable_aucune_trace_dans_le_profil_hote() {
        let t = Instant::now();
        let mut tracker = RecentTracker::with_shell_allowed(false);
        tracker.on_file_loaded(r"D:\Films\A.mkv", t);
        assert_eq!(
            tracker.poll(
                r"D:\Films\A.mkv",
                true,
                true,
                t + Duration::from_secs(1)
            ),
            None
        );
    }

    #[test]
    fn identite_par_mode_et_echec_memorise() {
        use crate::settings::DataMode;
        // Profil : identité installée ; portable et
        // surcharge : identité distincte stable, jamais
        // partagée avec l'installé.
        assert_eq!(
            app_user_model_id_for_mode(DataMode::Profile),
            "Pandia.PandiaNeuf"
        );
        assert_eq!(
            app_user_model_id_for_mode(DataMode::Portable),
            "Pandia.PandiaNeuf.Portable"
        );
        assert_eq!(
            app_user_model_id_for_mode(DataMode::Override),
            "Pandia.PandiaNeuf.Portable"
        );
        assert!(valid_app_user_model_id(PORTABLE_APP_USER_MODEL_ID));
        assert_ne!(APP_USER_MODEL_ID, PORTABLE_APP_USER_MODEL_ID);
        // Ajouts : profil + pose réussie seulement.
        // Échec de pose mémorisé = aucun ajout, portable
        // = aucun ajout même pose réussie.
        assert!(recents_allowed(DataMode::Profile, true));
        assert!(!recents_allowed(DataMode::Profile, false));
        assert!(!recents_allowed(DataMode::Portable, true));
        assert!(!recents_allowed(DataMode::Override, true));
        assert!(identity_allows_recents(IdentityState::ProfileOk));
        for state in [
            IdentityState::Unset,
            IdentityState::PortableOk,
            IdentityState::Failed,
        ] {
            assert!(!identity_allows_recents(state), "{state:?}");
        }
    }

    #[test]
    fn chemins_dangereux_refuses() {
        // Namespace device et préfixes étendus non
        // fichier : jamais un média, jamais un récent.
        for bad in [
            r"\\.\PhysicalDrive0",
            r"\\.\C:\Films\ep1.mkv",
            "//./C:/Films/ep1.mkv",
            r"\\?\GLOBALROOT\Device\ep1.mkv",
            r"\\?\Volume{12345678-1234-1234-1234-123456789abc}\ep1.mkv",
        ] {
            assert!(
                matches!(
                    decide(bad, true, None),
                    RecentDecision::Skip(_)
                ),
                "{bad}"
            );
        }
        // Flux alternatifs NTFS (colon hors lecteur).
        for bad in [
            r"D:\Films\ep1.mkv:flux",
            r"D:\Films:ads\ep1.mkv",
            r"\\nas\films\ep1.mkv:flux",
            r"\\nas:445\films\ep1.mkv",
        ] {
            assert_eq!(
                decide(bad, true, None),
                RecentDecision::Skip(SkipReason::Invalid),
                "{bad}"
            );
        }
        // Composant à point ou espace final.
        for bad in [
            r"D:\Films.\ep1.mkv",
            r"D:\Films \ep1.mkv",
            r"D:\Films\ep1.mkv.",
            "D:\\Films\\ep1.mkv ",
            r"\\nas\films.\ep1.mkv",
        ] {
            assert_eq!(
                decide(bad, true, None),
                RecentDecision::Skip(SkipReason::Invalid),
                "{bad}"
            );
        }
        // Noms réservés, avec ou sans extension, casse
        // libre, dossiers compris ; voisins légitimes
        // acceptés (préfixe/suffixe, COM10, console).
        for bad in [
            r"D:\Films\CON.mkv",
            r"D:\Films\nul.mp3",
            r"D:\AUX\ep1.mkv",
            r"D:\Films\com1.mkv",
            r"D:\Films\LPT9.mp4",
            r"\\nas\films\prn.mkv",
            r"\\nas\films\aux\ep1.mkv",
        ] {
            assert_eq!(
                decide(bad, true, None),
                RecentDecision::Skip(SkipReason::Invalid),
                "{bad}"
            );
        }
        // En-tête UNC exempté des noms réservés : serveur
        // `aux`, partage `con`/`aux`/`C$`, FQDN à point
        // final désignent bien le média réseau ; le
        // dossier/fichier après le partage, lui, reste
        // jugé (cas refusés ci-dessus).
        for good in [
            r"\\aux\films\ep1.mkv",
            r"\\nas\con\ep1.mkv",
            r"\\nas\aux\ep1.mkv",
            r"\\nas\C$\ep1.mkv",
            r"\\nas.\films\ep1.mkv",
            r"D:\Films\console.mkv",
            r"D:\Films\com10.mkv",
            r"D:\Films\auxiliaire.mp3",
            r"D:\Films\ep1 .mkv",
        ] {
            assert!(
                matches!(decide(good, true, None), RecentDecision::Add { .. }),
                "{good}"
            );
        }
        // En-tête UNC fautif malgré l'exemption : serveur
        // à espace ou étiquette vide, partage à espace
        // final (point final déjà couvert plus haut).
        for bad in [
            r"\\na s\films\ep1.mkv",
            r"\\nas..local\films\ep1.mkv",
            "\\\\nas\\films \\ep1.mkv",
        ] {
            assert_eq!(
                decide(bad, true, None),
                RecentDecision::Skip(SkipReason::Invalid),
                "{bad}"
            );
        }
        // Caractères interdits Windows.
        for bad in [
            r"D:\Films\ep<1>.mkv",
            r"D:\Films\ep|1.mkv",
            r"D:\Films\ep*1.mkv",
            r"D:\Films\ep?1.mkv",
        ] {
            assert_eq!(
                decide(bad, true, None),
                RecentDecision::Skip(SkipReason::Invalid),
                "{bad}"
            );
        }
    }

    #[test]
    fn chemins_longs_forme_etendue_resolue() {
        // Ordinaire > 260 : forme étendue construite
        // depuis le chemin résolu, jamais refus sec ni
        // verbatim.
        let long_dir = "dossier\\".repeat(40);
        let ordinary = format!(r"D:\{long_dir}ep1.mkv");
        assert!(ordinary.chars().count() > 260);
        assert_eq!(
            add_path(decide(&ordinary, true, None)),
            format!(r"\\?\{ordinary}")
        );
        // Étendu long avec .. et / : résolu lexicalement
        // avant rendu, aucun .. verbatim ne survit.
        let extended = format!(
            r"\\?\D:/{}/../ep1.mkv",
            "dossier/".repeat(40).trim_end_matches('/')
        );
        let rendered = add_path(decide(&extended, true, None));
        assert!(rendered.starts_with(r"\\?\D:\"), "{rendered}");
        assert!(!rendered.contains(".."), "{rendered}");
        assert!(!rendered[4..].contains('/'), "{rendered}");
        assert!(rendered.ends_with(r"\ep1.mkv"), "{rendered}");
        // UNC long : forme étendue UNC reconstruite.
        let unc = format!(r"\\nas\films\{long_dir}ep1.mkv");
        assert_eq!(
            add_path(decide(&unc, true, None)),
            format!(r"\\?\UNC\nas\films\{long_dir}ep1.mkv")
        );
        // Court ordinaire : forme ordinaire inchangée.
        assert_eq!(
            add_path(decide(r"D:\Films\ep1.mkv", true, None)),
            r"D:\Films\ep1.mkv"
        );
    }

    #[test]
    fn branchement_interface_et_scripts_verrouilles() {
        // Mode de données déterminé et identité posée
        // avant l'instance unique et toute fenêtre,
        // verdict d'identité branché sur le tracker,
        // confirmation sur FileLoaded, erreur et réglage
        // existant : un module pur non branché ne remplit
        // aucune Jump List.
        let main = include_str!("main.rs");
        for needle in [
            "let data_mode = Settings::data_dir_and_mode().1;",
            "pandia_neuf::jump_list::set_app_user_model_id(data_mode)",
            "pandia_neuf::jump_list::recents_allowed(",
            "data_mode, shell_identity_ok",
            "recent_tracker.on_file_loaded(",
            "recent_tracker.on_error();",
            "recent_tracker.poll(",
            "pandia_neuf::jump_list::dispatch_recent_job(",
            "pandia_neuf::jump_list::drain_recent_completions(",
            "recent_tracker.cancel_queued();",
            "\"general.record_history\"",
        ] {
            assert!(main.contains(needle), "branchement manquant : {needle}");
        }
        let mode_at = main
            .find("let data_mode = Settings::data_dir_and_mode().1;")
            .unwrap();
        let set_at = main
            .find("pandia_neuf::jump_list::set_app_user_model_id(data_mode)")
            .unwrap();
        let gate_at = main.find("single_instance::gate(").unwrap();
        assert!(mode_at < set_at && set_at < gate_at,
            "mode puis identité, avant tout le reste");
        // Attribution explicite verrouillée dans le code :
        // SHARD_APPIDINFOIDLIST (5), PIDL construit et
        // libéré, jamais SHARD_PATHW seul. Worker borné
        // hors UI, COM STA initialisé/équilibré, spawn
        // sans panique.
        let source = include_str!("jump_list.rs");
        for needle in [
            "const SHARD_APPIDINFOIDLIST: u32 = 5;",
            "ILCreateFromPathW(wide_path.as_ptr())",
            "ILFree(pidl)",
            "psz_app_id: wide_id.as_ptr()",
            "identity_allows_recents(identity_state())",
            "std::thread::Builder::new()",
            ".is_ok()",
            "CoInitializeEx(",
            "COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE",
            "CoUninitialize()",
            "on_recent_finished(&job.key, false)",
        ] {
            assert!(source.contains(needle), "attribution sans {needle}");
        }
        assert!(
            !main.contains("add_to_recent_docs"),
            "appel Shell direct depuis le thread interface réintroduit"
        );
        assert!(
            !source.contains(concat!("const SHARD_", "PATHW")),
            "attribution par chemin seul réintroduite : attribution perdue"
        );
        // Raccourcis installés : même identifiant, propriété
        // shell System.AppUserModel.ID (GUID documenté
        // PKEY_AppUserModel_ID, pid 5), posé et relu.
        // Préflight COM borné avant toute copie, destination
        // .lnk reparse refusée, avertissement licences en
        // un seul exemplaire.
        let install = include_str!("../packaging/install.ps1");
        for needle in [
            APP_USER_MODEL_ID,
            "System.AppUserModel.ID",
            "9F4C2855-9F79-4E39-A8AB-E1D42DE1D5F3",
            "Set-ShortcutAppUserModelId",
            "function Test-ShortcutAppIdPreflight",
            "PandiaNeuf-preflight-",
            "function Assert-ShortcutDestination",
            "Test-ShortcutAppIdPreflight $exeSource",
        ] {
            assert!(install.contains(needle), "install.ps1 sans {needle}");
        }
        let preflight_at = install
            .find("Test-ShortcutAppIdPreflight $exeSource")
            .unwrap();
        let copy_at = install.find("Copy-Item -LiteralPath $copy.Source").unwrap();
        assert!(preflight_at < copy_at,
            "préflight avant toute copie, pas d'installation partielle");
        assert_eq!(
            install
                .matches("les licences des composants ne seront pas installees")
                .count(),
            1,
            "avertissement licences dupliqué"
        );
        // Mise à jour/rollback : identité reposée sur les
        // raccourcis existants appartenant à Pandia (cible
        // vérifiée), jamais recréés, aucun scan du profil ;
        // désinstallation : retirés comme avant.
        let update = include_str!("../packaging/update.ps1");
        for needle in [
            APP_USER_MODEL_ID,
            "function Repair-ShortcutAppUserModelIds",
            "function Test-ShortcutBelongsToPandia",
            "function Test-ShortcutAppIdPreflight",
            "Repair-ShortcutAppUserModelIds $InstallDir",
            "'Desktop', 'Programs'",
            "jamais recrees",
        ] {
            assert!(update.contains(needle), "update.ps1 sans {needle}");
        }
        assert!(
            !update.contains("*.lnk"),
            "update.ps1 scanne le profil à la recherche de raccourcis"
        );
        // PropVariant C# : contrat x64 de 24 octets
        // (vt offset 0, pwszVal offset 8, union 16) dans
        // les deux scripts, jamais l'ancien 16 tronqué.
        for script in [install, update] {
            assert!(
                script.contains(
                    "[StructLayout(LayoutKind.Explicit, Size = 24)]"
                ),
                "PropVariant sans Size = 24 (contrat x64)"
            );
            assert!(
                !script.contains("Size = 16"),
                "PropVariant tronqué Size = 16 réintroduit"
            );
            assert!(script.contains("[FieldOffset(0)] public ushort vt;"));
            assert!(
                script.contains("[FieldOffset(8)] public IntPtr pwszVal;")
            );
        }
        let uninstall = include_str!("../packaging/uninstall.ps1");
        assert!(uninstall.contains("PandiaNeuf.lnk"));
    }

}
