//! Fichier > Supprimer le fichier en cours, façon IINA :
//! déplacement vers la corbeille du système, jamais de
//! suppression définitive silencieuse.
//!
//! Trois couches :
//! - logique pure testable : éligibilité (fichier local
//!   existant en cours seulement), message de confirmation
//!   nommant le fichier, plan d'après-suppression (élément
//!   suivant ou état vide) ;
//! - déplacement réel : Windows `SHFileOperationW` avec
//!   `FOF_ALLOWUNDO` (corbeille, récupérable), chargé
//!   dynamiquement depuis `shell32.dll` comme les autres
//!   appels système du projet — aucune dépendance ajoutée.
//!   Linux : `gio trash` (corbeille freedesktop). Autre
//!   système : refus explicite, rien n'est supprimé ;
//! - l'ordre sûr (essai sans couper la lecture, arrêt puis
//!   réessais courts bornés si le verrou Windows bloque,
//!   reprise du film si l'échec persiste) vit dans
//!   `main.rs`, qui seul connaît libmpv, la playlist et
//!   l'historique.
//!
//! Succès jamais cru sur parole : après l'appel système,
//! l'absence du fichier est revérifiée ([`verify_outcome`])
//! avant tout nettoyage playlist/historique, et `main.rs`
//! revérifie encore avant de nettoyer. Fichier toujours
//! présent, ou présence indéterminable (erreur disque autre
//! que « introuvable ») = échec, reprise de lecture, rien
//! n'est retiré des listes. `Path::exists` ne sert pas à
//! cette preuve : il rend `false` sur toute erreur, ce qui
//! confondrait un chemin illisible avec un fichier parti.
//!
//! Chemins longs Windows : l'API shell (`SHFileOperationW`)
//! reste limitée à `MAX_PATH` (260 unités UTF-16, zéro
//! terminal compris, donc 259 utiles) et rejette le préfixe
//! verbatim `\\?\`, même sous la limite. Le préfixe n'est
//! donc appliqué qu'aux sondes disque (éligibilité,
//! existence), où il est sûr et lève la limite ; il n'est
//! jamais passé à l'API shell. Au-delà de 259, refus
//! explicite avant confirmation plutôt qu'un échec opaque
//! de l'API shell : raccourcir le chemin puis réessayer.
//! Garde-fous « jamais définitif » : flux réseau, chemins
//! UNC et (sous Windows) lecteurs non fixes sont refusés
//! avant tout appel, car la corbeille n'y est pas garantie.
//! `FOF_NOCONFIRMATION` n'est volontairement pas posé et
//! `FOF_WANTNUKEWARNING` l'est : si Windows ne peut pas
//! recycler (corbeille désactivée, fichier trop gros), il
//! avertit lui-même avant toute suppression définitive et
//! l'utilisateur peut annuler — Pandia ne la fait jamais
//! en silence.
//!
//! TOCTOU de la modale : entre l'ouverture de la
//! confirmation et le clic « Mettre à la corbeille », un
//! autre programme peut remplacer ou modifier le fichier
//! au même chemin — l'utilisateur n'a confirmé que
//! l'ancien. L'identité du fichier (chemin canonique
//! normalisé, taille, date de modification, et couple
//! volume/index quand il est accessible sans dépendance :
//! `dev`/`ino` Unix, numéro de série de volume + index de
//! fichier Windows via `GetFileInformationByHandle`
//! chargé dynamiquement) est donc capturée à l'ouverture
//! ([`capture_identity`]) et revérifiée juste avant chaque
//! tentative de corbeille ([`move_to_trash_verified`]).
//! Différence, disparition ou identité devenue illisible =
//! refus avant tout appel système : rien n'est supprimé
//! et, à la première tentative, la lecture n'a pas été
//! touchée. Limite honnête : l'API corbeille travaille par
//! chemin, pas par descripteur ouvert ; il reste une
//! fenêtre de quelques microsecondes entre la
//! revérification et l'appel système, contre toute la
//! durée d'affichage de la modale auparavant.
//!
//! Lecture seule : détectée à l'ouverture de la
//! confirmation (faits disque de l'éligibilité, portés
//! par le candidat) et signalée dans la modale — Windows
//! peut refuser de recycler un fichier en lecture seule.
//! Ce n'est pas un refus d'éligibilité : l'utilisateur
//! peut quand même confirmer, mais Pandia ne force
//! jamais rien (l'attribut lecture seule n'est ni retiré
//! ni contourné, aucune suppression définitive de
//! remplacement).
//!
//! Échecs différenciés : la notice dit la cause quand
//! elle est connue — verrouillé/accès refusé, absent,
//! chemin trop long, ou autre code système affiché tel
//! quel — au lieu d'un « refusé par le système »
//! générique. Le mapping code système / nature d'erreur
//! / détail système → cause est pur et testé
//! ([`TrashFailureCause`]) ; il décide aussi si arrêter
//! la lecture pour réessayer a un sens (verrou probable
//! ou cause inconnue) ou non (absent, chemin trop long :
//! refus sans couper la lecture).

use std::path::Path;
use std::time::SystemTime;

/// Faits disque sur le fichier courant, relevés par
/// l'appelant (ou [`file_facts`]) : l'éligibilité pure ne
/// touche pas au disque, elle est donc testable partout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FileFacts {
    pub exists: bool,
    pub is_file: bool,
    pub is_symlink: bool,
    /// Attribut lecture seule du fichier (Windows :
    /// `FILE_ATTRIBUTE_READONLY` via std ; Unix : aucun
    /// bit d'écriture). Signalé dans la confirmation,
    /// jamais un refus ni un forçage (voir en-tête).
    pub readonly: bool,
}

/// Reste d'un chemin verbatim Windows de lecteur local
/// (`\\?\D:\…` ou `//?/D:/…` → `D:\…` / `D:/…`), sinon
/// `None`. Le verbatim UNC (`\\?\UNC\…`) n'en est pas un :
/// c'est du réseau, refusé comme tel.
fn verbatim_drive_rest(path: &str) -> Option<&str> {
    let rest = path
        .strip_prefix(r"\\?\")
        .or_else(|| path.strip_prefix("//?/"))?;
    let bytes = rest.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
    {
        Some(rest)
    } else {
        None
    }
}

fn is_verbatim_unc(path: &str) -> bool {
    let Some(rest) = path
        .strip_prefix(r"\\?\")
        .or_else(|| path.strip_prefix("//?/"))
    else {
        return false;
    };
    rest.get(..4).is_some_and(|head| {
        head.eq_ignore_ascii_case(r"UNC\") || head.eq_ignore_ascii_case("UNC/")
    })
}

/// Forme verbatim `\\?\D:\…` d'un chemin de lecteur local
/// propre, pour les seules sondes disque Windows
/// (éligibilité, existence) : elle lève la limite
/// `MAX_PATH` des API fichier. Jamais passée à
/// `SHFileOperationW`, qui la rejette. `None` si le
/// préfixe serait faux : chemin relatif, UNC/réseau, ou
/// composant `.` / `..` (le verbatim désactive toute
/// normalisation, ces composants y deviendraient des noms
/// littéraux introuvables). Pur et testable partout.
pub fn verbatim_probe_path(path: &str) -> Option<String> {
    let path = path.trim();
    let rest = match verbatim_drive_rest(path) {
        Some(rest) => rest,
        None if is_verbatim_unc(path)
            || path.starts_with("\\\\")
            || path.starts_with("//") =>
        {
            return None;
        }
        None => path,
    };
    let bytes = rest.as_bytes();
    if bytes.len() < 3
        || !bytes[0].is_ascii_alphabetic()
        || bytes[1] != b':'
        || !matches!(bytes[2], b'\\' | b'/')
    {
        return None;
    }
    let normalized = rest.replace('/', "\\");
    if normalized[3..]
        .split('\\')
        .any(|part| part == "." || part == "..")
    {
        return None;
    }
    Some(format!(r"\\?\{normalized}"))
}

/// Chemin réellement sondé sur disque : sous Windows, la
/// forme verbatim quand elle est sûre (voir
/// [`verbatim_probe_path`]), sinon le chemin tel quel.
/// Hors Windows, toujours tel quel.
fn fs_probe_path(path: &Path) -> std::borrow::Cow<'_, Path> {
    #[cfg(windows)]
    {
        if let Some(probe) = path.to_str().and_then(verbatim_probe_path) {
            return std::borrow::Cow::Owned(std::path::PathBuf::from(probe));
        }
    }
    std::borrow::Cow::Borrowed(path)
}

/// Relève les faits disque d'un chemin : lien symbolique
/// détecté sans le suivre, fichier régulier en le suivant.
/// Sous Windows, sonde en verbatim quand c'est sûr, donc
/// un fichier au chemin très long est vu correctement
/// (puis refusé proprement pour la corbeille shell, voir
/// [`DeleteRefusal::PathTooLong`]).
pub fn file_facts(path: &Path) -> FileFacts {
    let probe = fs_probe_path(path);
    let link = std::fs::symlink_metadata(&*probe);
    // Métadonnées du fichier suivi (pas du lien) : c'est
    // son attribut lecture seule que Windows opposera
    // éventuellement à la corbeille.
    let followed = std::fs::metadata(&*probe);
    FileFacts {
        exists: link.is_ok(),
        is_file: followed.as_ref().map(|m| m.is_file()).unwrap_or(false),
        is_symlink: link.map(|m| m.file_type().is_symlink()).unwrap_or(false),
        readonly: followed
            .map(|m| m.permissions().readonly())
            .unwrap_or(false),
    }
}

/// Présence du fichier après une tentative de corbeille,
/// en trois états : seule une absence prouvée (`Gone`,
/// erreur « introuvable ») autorise le nettoyage des
/// listes. Une erreur disque d'autre nature est
/// `Unknown`, jamais assimilée à une disparition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Existence {
    Gone,
    Present,
    Unknown,
}

/// Sonde la présence sans suivre un éventuel lien final
/// (un lien pendant compte comme présent, pas comme
/// disparu). Sous Windows, verbatim quand c'est sûr :
/// un chemin très long encore présent est vu présent.
pub fn probe_existence(path: &Path) -> Existence {
    match std::fs::symlink_metadata(&*fs_probe_path(path)) {
        Ok(_) => Existence::Present,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Existence::Gone,
        Err(_) => Existence::Unknown,
    }
}

/// Fichier prêt à être confirmé puis mis à la corbeille.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeleteCandidate {
    /// Chemin tel que connu du lecteur (current_path).
    pub path: String,
    /// Nom seul, nettoyé pour l'affichage de confirmation.
    pub file_name: String,
    /// Lecture seule relevée à l'ouverture de la
    /// confirmation : signalée dans la modale (Windows
    /// peut refuser, rien ne sera forcé), sans bloquer
    /// l'éligibilité.
    pub readonly: bool,
}

/// Refus d'éligibilité, avec message affichable tel quel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteRefusal {
    NoMedia,
    NoCurrentFile,
    RemoteStream,
    NetworkPath,
    Missing,
    NotAFile,
    Symlink,
    NoFileName,
    /// Chemin de lecteur Windows trop long pour l'API
    /// shell de la corbeille (`MAX_PATH`), détecté avant
    /// confirmation : refus explicite, rien n'est tenté.
    PathTooLong,
    UnsupportedPlatform,
}

impl DeleteRefusal {
    pub fn message_fr(self) -> &'static str {
        match self {
            DeleteRefusal::NoMedia => "Aucun fichier en cours à supprimer",
            DeleteRefusal::NoCurrentFile => "Aucun fichier en cours à supprimer",
            DeleteRefusal::RemoteStream => {
                "Flux distant : rien à mettre à la corbeille"
            }
            DeleteRefusal::NetworkPath => {
                "Fichier sur le réseau : la corbeille Windows n'y est pas garantie, suppression refusée pour ne rien perdre définitivement"
            }
            DeleteRefusal::Missing => {
                "Fichier introuvable sur le disque : rien n'a été supprimé"
            }
            DeleteRefusal::NotAFile => {
                "Ce n'est pas un fichier : rien n'a été supprimé"
            }
            DeleteRefusal::Symlink => {
                "Lien symbolique : suppression refusée pour ne pas confondre le lien et le vrai fichier"
            }
            DeleteRefusal::NoFileName => {
                "Chemin sans nom de fichier : rien n'a été supprimé"
            }
            DeleteRefusal::PathTooLong => {
                "Chemin trop long pour la corbeille Windows (plus de 259 caractères, limite du système) : rien n'a été supprimé. Raccourcissez le chemin, par exemple en renommant un dossier parent ou en déplaçant le fichier plus près de la racine du disque, puis réessayez."
            }
            DeleteRefusal::UnsupportedPlatform => {
                "Corbeille non prise en charge sur ce système : rien n'a été supprimé"
            }
        }
    }

    /// Même refus dans la langue de l'interface ; le
    /// français est celui de [`DeleteRefusal::message_fr`],
    /// strictement inchangé.
    pub fn message_lang(self, lang_en: bool) -> &'static str {
        if !lang_en {
            return self.message_fr();
        }
        match self {
            DeleteRefusal::NoMedia => "There is no current file to delete",
            DeleteRefusal::NoCurrentFile => "There is no current file to delete",
            DeleteRefusal::RemoteStream => {
                "Remote stream: there is nothing to move to the trash"
            }
            DeleteRefusal::NetworkPath => {
                "Network file: the Windows trash isn't guaranteed there, so deletion was refused to avoid losing it permanently"
            }
            DeleteRefusal::Missing => {
                "File not found on disk: nothing was deleted"
            }
            DeleteRefusal::NotAFile => {
                "This is not a file: nothing was deleted"
            }
            DeleteRefusal::Symlink => {
                "Symbolic link: deletion was refused so the link isn't confused with the actual file"
            }
            DeleteRefusal::NoFileName => {
                "Path has no file name: nothing was deleted"
            }
            DeleteRefusal::PathTooLong => {
                "Path too long for the Windows trash (over 259 characters, a system limit): nothing was deleted. Shorten the path, for example by renaming a parent folder or moving the file closer to the root of the drive, then try again."
            }
            DeleteRefusal::UnsupportedPlatform => {
                "Trash is not supported on this system: nothing was deleted"
            }
        }
    }
}

/// La corbeille réelle est-elle branchée sur ce système ?
/// (Windows `SHFileOperationW`, Linux `gio trash`.)
pub const fn trash_supported() -> bool {
    cfg!(any(windows, target_os = "linux"))
}

/// Nom de fichier d'un chemin, séparateurs Windows et Unix
/// confondus (le chemin courant peut venir de libmpv avec
/// l'un ou l'autre). `None` si le chemin finit par un
/// séparateur ou ne contient aucun nom.
fn raw_file_name(path: &str) -> Option<&str> {
    let trimmed = path.trim();
    if trimmed.is_empty() || trimmed.ends_with(['/', '\\']) {
        return None;
    }
    let name = trimmed.rsplit(['/', '\\']).next().unwrap_or("");
    if name.is_empty() || name == "." || name == ".." {
        None
    } else {
        Some(name)
    }
}

/// Nom affichable dans la confirmation : contrôles et
/// marques de direction Unicode neutralisés (un nom piégé
/// ne doit pas inverser le texte de la confirmation),
/// blancs réduits, borné sans perdre le début du nom.
pub fn display_file_name(name: &str) -> String {
    let mut out = String::new();
    let mut last_space = true;
    for c in name.chars() {
        let c = if c.is_control()
            || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        {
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
    }
    let out = out.trim().to_string();
    const MAX: usize = 120;
    if out.chars().count() > MAX {
        let kept: String = out.chars().take(MAX - 1).collect();
        format!("{}…", kept.trim_end())
    } else {
        out
    }
}

/// Longueur maximale, en unités UTF-16, d'un chemin passé
/// à `SHFileOperationW` : `MAX_PATH` vaut 260 zéro terminal
/// compris, donc 259 utiles. L'API shell reste limitée à
/// `MAX_PATH` et rejette le préfixe verbatim `\\?\` (même
/// sous la limite) : aucun préfixe ne peut donc sauver un
/// chemin plus long côté corbeille, d'où le refus explicite
/// avant confirmation plutôt qu'un échec opaque de l'API.
pub const MAX_SHELL_PATH_UTF16: usize = 259;

/// Ce chemin de lecteur Windows dépasse-t-il ce que l'API
/// shell de la corbeille accepte ? Mesuré en unités UTF-16
/// (l'unité de `MAX_PATH`), préfixe verbatim retiré et
/// séparateurs normalisés d'abord. Un chemin qui n'est pas
/// un chemin de lecteur absolu n'est pas jugé ici : son
/// absolu canonique est revérifié dans
/// `windows_move_to_trash` avant tout appel shell. Pur.
pub fn windows_shell_path_too_long(path: &str) -> bool {
    let rest = verbatim_drive_rest(path.trim()).unwrap_or_else(|| path.trim());
    let bytes = rest.as_bytes();
    if bytes.len() < 3
        || !bytes[0].is_ascii_alphabetic()
        || bytes[1] != b':'
        || !matches!(bytes[2], b'\\' | b'/')
    {
        return false;
    }
    rest.encode_utf16().count() > MAX_SHELL_PATH_UTF16
}

/// Éligibilité pure : seulement un fichier local existant,
/// en cours de lecture. Tout le reste est refusé avec une
/// raison affichable, avant la moindre confirmation.
pub fn eligibility(
    has_media: bool,
    current_path: Option<&str>,
    facts: FileFacts,
) -> Result<DeleteCandidate, DeleteRefusal> {
    eligibility_inner(has_media, current_path, facts, cfg!(windows))
}

/// Éligibilité d'un fichier d'historique (cahier §4 :
/// « Déplacer dans la corbeille… » du menu contextuel),
/// pas forcément en cours de lecture : mêmes refus que
/// [`eligibility`] (flux, réseau/UNC, absent, lien,
/// chemin trop long), sans exiger de média. La
/// confirmation et l'identité restent obligatoires.
pub fn eligibility_history(
    path: &str,
    facts: FileFacts,
) -> Result<DeleteCandidate, DeleteRefusal> {
    eligibility_inner(true, Some(path), facts, cfg!(windows))
}

/// Candidat corbeille d'historique depuis le seul chemin :
/// flux et réseau/UNC refusés sur la forme, avant toute
/// sonde disque (un NAS muet ne doit jamais figer
/// l'interface à l'ouverture du menu), puis éligibilité
/// complète avec faits réels.
pub fn history_candidate(
    path: &str,
) -> Result<DeleteCandidate, DeleteRefusal> {
    let trimmed = path.trim();
    if (trimmed.contains("://") && verbatim_drive_rest(trimmed).is_none())
        || trimmed == "-"
    {
        return Err(DeleteRefusal::RemoteStream);
    }
    if is_verbatim_unc(trimmed)
        || trimmed.starts_with("\\\\")
        || trimmed.starts_with("//")
    {
        return Err(DeleteRefusal::NetworkPath);
    }
    eligibility_history(
        path,
        file_facts(std::path::Path::new(path)),
    )
}

/// L'entrée d'historique peut-elle proposer la corbeille
/// active dans son menu ? Même verdict que
/// [`history_candidate`], sans sonde réseau.
pub fn history_trash_enabled(path: &str) -> bool {
    history_candidate(path).is_ok()
}

/// `windows_shell` = la corbeille passera par l'API shell
/// Windows (limite `MAX_PATH`) ; paramètre explicite pour
/// que le refus chemin-trop-long soit testable hors
/// Windows. Sous Linux (`gio trash`), pas de telle limite.
fn eligibility_inner(
    has_media: bool,
    current_path: Option<&str>,
    facts: FileFacts,
    windows_shell: bool,
) -> Result<DeleteCandidate, DeleteRefusal> {
    if !has_media {
        return Err(DeleteRefusal::NoMedia);
    }
    let path = current_path.map(str::trim).filter(|p| !p.is_empty())
        .ok_or(DeleteRefusal::NoCurrentFile)?;
    // Tout schéma « xxx:// » est un flux ou un protocole
    // libmpv (https, rtsp, dvd…), jamais un fichier local.
    // Un chemin Windows « C:\… » ne contient pas « :// ».
    // Exception : le verbatim « //?/D:/… », local malgré
    // ses barres obliques, traité juste après.
    if (path.contains("://") && verbatim_drive_rest(path).is_none()) || path == "-" {
        return Err(DeleteRefusal::RemoteStream);
    }
    // Verbatim de lecteur local : le préfixe est retiré du
    // candidat, pour que playlist/historique (clés sans
    // préfixe) et l'API shell (qui rejette le préfixe)
    // voient le même chemin ordinaire. Verbatim UNC et
    // UNC/réseau : pas de corbeille garantie, refusés.
    let effective = if let Some(rest) = verbatim_drive_rest(path) {
        rest
    } else if is_verbatim_unc(path)
        || path.starts_with("\\\\")
        || path.starts_with("//")
    {
        return Err(DeleteRefusal::NetworkPath);
    } else {
        path
    };
    let file_name = raw_file_name(effective).ok_or(DeleteRefusal::NoFileName)?;
    if !facts.exists {
        return Err(DeleteRefusal::Missing);
    }
    if facts.is_symlink {
        return Err(DeleteRefusal::Symlink);
    }
    if !facts.is_file {
        return Err(DeleteRefusal::NotAFile);
    }
    // Avant confirmation, donc avant tout arrêt de lecture :
    // l'utilisateur apprend la limite et le remède, la
    // lecture n'est pas touchée.
    if windows_shell && windows_shell_path_too_long(effective) {
        return Err(DeleteRefusal::PathTooLong);
    }
    if !trash_supported() {
        return Err(DeleteRefusal::UnsupportedPlatform);
    }
    // Lecture seule : pas un refus. Le candidat la porte
    // jusqu'à la modale, qui prévient que Windows peut
    // refuser et que rien ne sera forcé.
    Ok(DeleteCandidate {
        path: effective.to_string(),
        file_name: display_file_name(file_name),
        readonly: facts.readonly,
    })
}

/// Message de confirmation : nomme le fichier, dit que
/// c'est la corbeille et que c'est récupérable, jamais
/// une suppression définitive. Fichier en lecture seule
/// (relevé à l'ouverture) : la modale le signale et
/// prévient que Windows peut refuser — confirmer reste
/// possible, mais rien ne sera forcé (attribut jamais
/// retiré par Pandia).
pub fn confirmation_message(file_name: &str, readonly: bool) -> String {
    confirmation_message_lang(file_name, readonly, false)
}

/// Même message dans la langue de l'interface ; le nom
/// du fichier n'est jamais traduit.
pub fn confirmation_message_lang(
    file_name: &str,
    readonly: bool,
    lang_en: bool,
) -> String {
    let name = display_file_name(file_name);
    let mut message = if lang_en {
        format!(
            "\u{201c}{name}\u{201d} will be moved to the trash. You can recover it there: this is not a permanent deletion."
        )
    } else {
        format!(
            "« {name} » sera déplacé dans la corbeille. Vous pourrez le récupérer là-bas : ce n'est pas une suppression définitive."
        )
    };
    if readonly {
        message.push_str(if lang_en {
            " Warning: this file is read-only. Windows may refuse to move it to the trash; Pandia will not force anything (the read-only attribute will not be removed)."
        } else {
            " Attention : ce fichier est en lecture seule. Windows peut refuser de le mettre à la corbeille ; Pandia ne forcera rien (l'attribut lecture seule ne sera pas retiré)."
        });
    }
    message
}

/// Identité du fichier capturée à l'ouverture de la
/// confirmation, revérifiée juste avant la corbeille :
/// c'est le fichier nommé dans la modale, pas seulement
/// son chemin. Un remplacement au même chemin (autre
/// contenu, même taille et date restaurée) est attrapé
/// par le couple volume/index quand il est disponible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileIdentity {
    /// Chemin canonique normalisé (liens/jonctions des
    /// dossiers parents résolus, préfixe verbatim Windows
    /// retiré, séparateurs `\` pour un chemin de lecteur).
    pub canonical_path: String,
    pub size: u64,
    pub modified: SystemTime,
    /// (volume, index du fichier) : Unix (`dev`, `ino`),
    /// Windows (numéro de série du volume, index 64 bits
    /// de `GetFileInformationByHandle`). `None` si le
    /// système ne l'a pas donné à la capture (poignée
    /// refusée, système autre) : taille, date et chemin
    /// canonique restent comparés.
    pub volume_and_index: Option<(u64, u64)>,
}

/// Normalise un chemin canonique pour comparaison
/// d'identité : préfixe verbatim de lecteur retiré,
/// séparateurs convertis en `\` pour un chemin de
/// lecteur Windows seulement (sous Unix, `\` est un
/// caractère de nom ordinaire, le chemin est gardé tel
/// quel). Pur et testable partout.
pub fn normalize_canonical_path(path: &str) -> String {
    let rest = verbatim_drive_rest(path).unwrap_or(path);
    let bytes = rest.as_bytes();
    if bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
    {
        rest.replace('/', "\\")
    } else {
        rest.to_string()
    }
}

/// Pourquoi l'identité revérifiée n'est plus celle
/// confirmée. Chaque message dit l'annulation et que
/// rien n'a été supprimé.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityChange {
    CanonicalPath,
    Size,
    Modified,
    VolumeOrIndex,
    /// L'index existait à la capture mais plus à la
    /// revérification : impossible de prouver que c'est
    /// le même fichier, on annule (échec fermé).
    IndexUnavailable,
    /// Fichier disparu, devenu lien/dossier, ou identité
    /// illisible à la revérification.
    Unreadable,
}

impl IdentityChange {
    pub fn message_fr(self) -> &'static str {
        match self {
            IdentityChange::CanonicalPath => {
                "Le fichier a changé depuis l'ouverture de la confirmation (son chemin réel n'est plus le même) : suppression annulée, rien n'a été supprimé"
            }
            IdentityChange::Size => {
                "Le fichier a changé depuis l'ouverture de la confirmation (sa taille a changé, il a été modifié ou remplacé) : suppression annulée, rien n'a été supprimé"
            }
            IdentityChange::Modified => {
                "Le fichier a changé depuis l'ouverture de la confirmation (sa date de modification a changé, il a été modifié ou remplacé) : suppression annulée, rien n'a été supprimé"
            }
            IdentityChange::VolumeOrIndex => {
                "Le fichier a changé depuis l'ouverture de la confirmation (ce n'est plus le même fichier sur le disque, il a été remplacé) : suppression annulée, rien n'a été supprimé"
            }
            IdentityChange::IndexUnavailable => {
                "Impossible de vérifier que c'est toujours le même fichier depuis l'ouverture de la confirmation : suppression annulée, rien n'a été supprimé"
            }
            IdentityChange::Unreadable => {
                "Le fichier a changé ou disparu depuis l'ouverture de la confirmation : suppression annulée, rien n'a été supprimé"
            }
        }
    }

    /// Même annulation dans la langue de l'interface ; le
    /// français est celui de [`IdentityChange::message_fr`],
    /// strictement inchangé.
    pub fn message_lang(self, lang_en: bool) -> &'static str {
        if !lang_en {
            return self.message_fr();
        }
        match self {
            IdentityChange::CanonicalPath => {
                "The file has changed since the confirmation dialog opened (its actual path is no longer the same): deletion cancelled, nothing was deleted"
            }
            IdentityChange::Size => {
                "The file has changed since the confirmation dialog opened (its size has changed; it was modified or replaced): deletion cancelled, nothing was deleted"
            }
            IdentityChange::Modified => {
                "The file has changed since the confirmation dialog opened (its modification date has changed; it was modified or replaced): deletion cancelled, nothing was deleted"
            }
            IdentityChange::VolumeOrIndex => {
                "The file has changed since the confirmation dialog opened (it is no longer the same file on disk; it was replaced): deletion cancelled, nothing was deleted"
            }
            IdentityChange::IndexUnavailable => {
                "Couldn't verify that this is still the same file since the confirmation dialog opened: deletion cancelled, nothing was deleted"
            }
            IdentityChange::Unreadable => {
                "The file has changed or disappeared since the confirmation dialog opened: deletion cancelled, nothing was deleted"
            }
        }
    }
}

/// Comparaison pure de deux identités. Le couple
/// volume/index n'est exigé que s'il était connu à la
/// capture : connu puis perdu = annulation (on ne peut
/// plus prouver), inconnu à la capture = les autres
/// champs font foi, même si la revérification l'obtient.
pub fn compare_identity(
    expected: &FileIdentity,
    actual: &FileIdentity,
) -> Result<(), IdentityChange> {
    if expected.canonical_path != actual.canonical_path {
        return Err(IdentityChange::CanonicalPath);
    }
    if expected.size != actual.size {
        return Err(IdentityChange::Size);
    }
    if expected.modified != actual.modified {
        return Err(IdentityChange::Modified);
    }
    match (expected.volume_and_index, actual.volume_and_index) {
        (Some(before), Some(after)) if before != after => {
            Err(IdentityChange::VolumeOrIndex)
        }
        (Some(_), None) => Err(IdentityChange::IndexUnavailable),
        _ => Ok(()),
    }
}

/// Capture l'identité du fichier à l'ouverture de la
/// confirmation. Échec fermé : lien, dossier, absent,
/// date de modification ou chemin canonique illisibles
/// = refus, la modale ne s'ouvre pas sur une identité
/// qu'on ne saurait pas revérifier. Le couple
/// volume/index, lui, est optionnel (voir
/// [`FileIdentity::volume_and_index`]).
pub fn capture_identity(path: &Path) -> Result<FileIdentity, TrashError> {
    capture_identity_lang(path, false)
}

/// Même capture, refus éventuel dans la langue de
/// l'interface : le message porté par [`TrashError`] est
/// figé à la création, la langue se choisit donc ici.
pub fn capture_identity_lang(
    path: &Path,
    lang_en: bool,
) -> Result<FileIdentity, TrashError> {
    let probe = fs_probe_path(path);
    let meta = std::fs::symlink_metadata(&*probe).map_err(|e| {
        // Cause différenciée (absent, accès refusé, chemin
        // trop long, autre code système affiché), refus
        // dans tous les cas : pas de modale à l'aveugle,
        // lecture jamais coupée pour une identité illisible.
        TrashError::Refused(
            classify_io_error(e.kind(), e.raw_os_error()).message_lang(lang_en),
        )
    })?;
    if meta.file_type().is_symlink() {
        return Err(TrashError::Refused(
            DeleteRefusal::Symlink.message_lang(lang_en).to_string(),
        ));
    }
    if !meta.is_file() {
        return Err(TrashError::Refused(
            DeleteRefusal::NotAFile.message_lang(lang_en).to_string(),
        ));
    }
    let modified = meta.modified().map_err(|_| {
        TrashError::Refused(if lang_en {
            "The file's modification date couldn't be read: there's no way to guarantee it's the same file when you confirm, so nothing was deleted".into()
        } else {
            "Date de modification du fichier illisible : impossible de garantir que c'est le même fichier à la confirmation, rien n'a été supprimé".into()
        })
    })?;
    // Sonde verbatim sous Windows : un chemin très long
    // se canonicalise quand même (puis le refus MAX_PATH
    // de l'éligibilité a déjà fermé la porte en amont).
    let canonical = std::fs::canonicalize(&*probe).map_err(|e| {
        TrashError::Refused(
            classify_io_error(e.kind(), e.raw_os_error()).message_lang(lang_en),
        )
    })?;
    Ok(FileIdentity {
        canonical_path: normalize_canonical_path(&canonical.to_string_lossy()),
        size: meta.len(),
        modified,
        volume_and_index: platform_volume_and_index(&meta, &canonical),
    })
}

#[cfg(unix)]
fn platform_volume_and_index(
    meta: &std::fs::Metadata,
    _canonical: &Path,
) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    Some((meta.dev(), meta.ino()))
}

#[cfg(windows)]
fn platform_volume_and_index(
    _meta: &std::fs::Metadata,
    canonical: &Path,
) -> Option<(u64, u64)> {
    windows_volume_and_index(canonical)
}

#[cfg(not(any(unix, windows)))]
fn platform_volume_and_index(
    _meta: &std::fs::Metadata,
    _canonical: &Path,
) -> Option<(u64, u64)> {
    None
}

/// Windows : (numéro de série du volume, index du
/// fichier) par `GetFileInformationByHandle`, chargé
/// dynamiquement de `kernel32.dll` comme les autres
/// appels système du projet — aucune dépendance
/// ajoutée (`MetadataExt` de std ne donne ni le volume
/// ni l'index en stable). Poignée ouverte en lecture
/// d'attributs seuls, partage lecture/écriture/
/// suppression maximal pour ne gêner ni libmpv ni la
/// corbeille qui suit, lien final non suivi. Tout échec
/// rend `None` : l'identité retombe sur chemin
/// canonique + taille + date, jamais un blocage.
#[cfg(windows)]
fn windows_volume_and_index(path: &Path) -> Option<(u64, u64)> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    #[repr(C)]
    struct FileTime {
        low: u32,
        high: u32,
    }
    /// Disposition `BY_HANDLE_FILE_INFORMATION` de
    /// winbase.h : une dérive doit casser la compilation.
    #[repr(C)]
    struct ByHandleFileInformation {
        file_attributes: u32,
        creation_time: FileTime,
        last_access_time: FileTime,
        last_write_time: FileTime,
        volume_serial_number: u32,
        file_size_high: u32,
        file_size_low: u32,
        number_of_links: u32,
        file_index_high: u32,
        file_index_low: u32,
    }
    const _: () = assert!(std::mem::size_of::<ByHandleFileInformation>() == 52);

    const FILE_READ_ATTRIBUTES: u32 = 0x0000_0080;
    const FILE_SHARE_ALL: u32 = 0x0000_0001 | 0x0000_0002 | 0x0000_0004;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let kernel = libloading::Library::new("kernel32.dll").ok()?;
        let create_file: libloading::Symbol<
            unsafe extern "system" fn(
                *const u16,
                u32,
                u32,
                *mut c_void,
                u32,
                u32,
                *mut c_void,
            ) -> *mut c_void,
        > = kernel.get(b"CreateFileW\0").ok()?;
        let get_information: libloading::Symbol<
            unsafe extern "system" fn(
                *mut c_void,
                *mut ByHandleFileInformation,
            ) -> i32,
        > = kernel.get(b"GetFileInformationByHandle\0").ok()?;
        let close_handle: libloading::Symbol<
            unsafe extern "system" fn(*mut c_void) -> i32,
        > = kernel.get(b"CloseHandle\0").ok()?;
        let handle = create_file(
            wide.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_ALL,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        );
        // INVALID_HANDLE_VALUE vaut -1, pas NULL.
        if handle.is_null() || handle as isize == -1 {
            return None;
        }
        let mut info: ByHandleFileInformation = std::mem::zeroed();
        let ok = get_information(handle, &mut info);
        close_handle(handle);
        if ok == 0 {
            return None;
        }
        let index = ((info.file_index_high as u64) << 32)
            | info.file_index_low as u64;
        Some((info.volume_serial_number as u64, index))
    }
}

/// Revérifie, à cet instant, que le fichier au chemin
/// est toujours celui capturé à l'ouverture de la
/// confirmation. Toute différence — ou une identité
/// devenue illisible, disparition comprise — est un
/// refus avant tout appel système : rien n'est supprimé,
/// l'appelant n'a pas à couper la lecture. L'échec de
/// recapture garde sa cause différenciée (introuvable,
/// accès refusé, lien ou dossier à la place, autre code
/// système) au lieu d'un « changé ou disparu » générique.
pub fn verify_identity(
    path: &Path,
    expected: &FileIdentity,
) -> Result<(), TrashError> {
    verify_identity_lang(path, expected, false)
}

/// Même revérification, refus éventuel dans la langue de
/// l'interface.
pub fn verify_identity_lang(
    path: &Path,
    expected: &FileIdentity,
    lang_en: bool,
) -> Result<(), TrashError> {
    let actual = capture_identity_lang(path, lang_en)?;
    compare_identity(expected, &actual).map_err(|change| {
        TrashError::Refused(change.message_lang(lang_en).to_string())
    })
}

/// Bouton focalisé dans la confirmation corbeille.
/// L'ouverture focalise toujours `Cancel` (le choix sûr) :
/// Entrée ou Espace immédiats annulent, confirmer demande
/// un geste explicite (Tab/flèche puis Entrée/Espace, ou
/// clic sur le bouton bleu).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteConfirmFocus {
    Cancel,
    Trash,
}

/// Touche reçue par la confirmation, déjà normalisée par
/// l'interface (voir [`DeleteConfirmKey::from_name`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteConfirmKey {
    /// Tabulation (Maj+Tab = sens inverse ; à deux boutons,
    /// les deux basculent).
    Tab { shift: bool },
    Left,
    Right,
    /// Entrée ou Espace : active le bouton focalisé, lui seul.
    Activate,
    Escape,
    /// Toute autre touche : avalée sans effet, la modale
    /// garde le clavier.
    Other,
}

impl DeleteConfirmKey {
    /// Nom normalisé par l'interface (`"Tab"`, `"Left"`,
    /// `"Right"`, `"Return"`, `" "`, `"Escape"`…) + Maj +
    /// modificateur Ctrl/Alt/Meta. Échap annule toujours,
    /// même modifié ; les autres raccourcis modifiés
    /// (Ctrl+Entrée…) ne font rien : seule la touche nue
    /// (Maj tolérée) agit sur la modale destructive.
    pub fn from_name(name: &str, shift: bool, modified: bool) -> Self {
        if name == "Escape" {
            return DeleteConfirmKey::Escape;
        }
        if modified {
            return DeleteConfirmKey::Other;
        }
        match name {
            "Tab" => DeleteConfirmKey::Tab { shift },
            "Left" => DeleteConfirmKey::Left,
            "Right" => DeleteConfirmKey::Right,
            "Return" | " " => DeleteConfirmKey::Activate,
            _ => DeleteConfirmKey::Other,
        }
    }
}

/// Ce que l'appelant doit faire après une touche.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteConfirmOutcome {
    /// Rester ouvert (focus éventuellement basculé).
    None,
    /// Fermer sans aucun effet.
    Cancel,
    /// Fermer et mettre à la corbeille.
    Confirm,
}

/// État clavier de la confirmation corbeille, pur et
/// testable : l'interface affiche l'anneau de focus selon
/// [`DeleteConfirm::trash_focused`] et renvoie les touches,
/// `main.rs` applique le résultat aux callbacks existants
/// (annulation/confirmation, clic inchangé).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeleteConfirm {
    focus: DeleteConfirmFocus,
}

impl Default for DeleteConfirm {
    fn default() -> Self {
        Self::new()
    }
}

impl DeleteConfirm {
    /// État d'ouverture : Annuler focalisé, toujours.
    pub fn new() -> Self {
        Self { focus: DeleteConfirmFocus::Cancel }
    }

    /// Réouverture : retour au choix sûr, quel que soit le
    /// focus laissé par la confirmation précédente.
    pub fn reset(&mut self) {
        self.focus = DeleteConfirmFocus::Cancel;
    }

    pub fn focus(&self) -> DeleteConfirmFocus {
        self.focus
    }

    pub fn trash_focused(&self) -> bool {
        self.focus == DeleteConfirmFocus::Trash
    }

    fn toggle(&mut self) {
        self.focus = match self.focus {
            DeleteConfirmFocus::Cancel => DeleteConfirmFocus::Trash,
            DeleteConfirmFocus::Trash => DeleteConfirmFocus::Cancel,
        };
    }

    /// Une touche dans la modale ouverte. Tab, Maj+Tab et
    /// les flèches gauche/droite basculent entre les deux
    /// boutons ; Entrée/Espace activent le bouton focalisé
    /// uniquement ; Échap annule quel que soit le focus.
    pub fn handle_key(&mut self, key: DeleteConfirmKey) -> DeleteConfirmOutcome {
        match key {
            DeleteConfirmKey::Tab { .. }
            | DeleteConfirmKey::Left
            | DeleteConfirmKey::Right => {
                self.toggle();
                DeleteConfirmOutcome::None
            }
            DeleteConfirmKey::Activate => match self.focus {
                DeleteConfirmFocus::Cancel => DeleteConfirmOutcome::Cancel,
                DeleteConfirmFocus::Trash => DeleteConfirmOutcome::Confirm,
            },
            DeleteConfirmKey::Escape => DeleteConfirmOutcome::Cancel,
            DeleteConfirmKey::Other => DeleteConfirmOutcome::None,
        }
    }
}

/// Plan d'après-suppression, pur : ce qui reste dans la
/// playlist et où la lecture reprend.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AfterDeletePlan {
    /// Chemins restants, ordre d'origine, doublons du
    /// fichier supprimé retirés (comparaison façon
    /// Windows, casse et séparateurs ignorés).
    pub remaining: Vec<String>,
    /// Indice dans `remaining` du premier élément après le
    /// fichier supprimé ; `None` = état vide propre, même
    /// s'il reste des éléments avant (on ne reboucle pas).
    pub next_index: Option<usize>,
    pub next_path: Option<String>,
}

pub fn plan_after_delete(playlist_paths: &[String], deleted_path: &str) -> AfterDeletePlan {
    let deleted_key = crate::launch::dedup_key(deleted_path);
    let first_deleted = playlist_paths
        .iter()
        .position(|p| crate::launch::dedup_key(p) == deleted_key);
    let mut remaining: Vec<String> = Vec::new();
    let mut next_index = None;
    for (i, path) in playlist_paths.iter().enumerate() {
        if crate::launch::dedup_key(path) == deleted_key {
            continue;
        }
        if next_index.is_none()
            && first_deleted.is_some_and(|first| i > first)
        {
            next_index = Some(remaining.len());
        }
        remaining.push(path.clone());
    }
    let next_path = next_index.map(|i| remaining[i].clone());
    AfterDeletePlan { remaining, next_index, next_path }
}

/// Indice du fichier dans la playlist d'origine, pour la
/// reprise après un échec de corbeille (lecture restaurée
/// à sa place, pas en fin de liste).
pub fn recovery_index(playlist_paths: &[String], path: &str) -> Option<usize> {
    let key = crate::launch::dedup_key(path);
    playlist_paths.iter().position(|p| crate::launch::dedup_key(p) == key)
}

/// Pauses avant chaque réessai corbeille après l'arrêt
/// libmpv (premier réessai immédiat), en millisecondes.
/// Le verrou du fichier se libère vite après `stop` : la
/// fermeture du démultiplexeur prend typiquement quelques
/// dizaines de millisecondes, le réessai immédiat réussit
/// donc souvent, et les pauses croissantes couvrent une
/// fermeture lente. Au-delà de ce budget, l'échec n'est
/// presque plus le verrou libmpv (autre processus, droits)
/// et insister ne ferait que figer l'interface : on rend
/// la main et la lecture reprend. Total des pauses :
/// 450 ms (≤ 500 ms), au plus 5 appels système — contre
/// 30 × 50 ms avant l'audit. Un mécanisme non bloquant
/// (thread + événement de fin) a été écarté : il faudrait
/// faire traverser candidat, playlist et historique entre
/// threads et gérer l'utilisateur qui ouvre un autre
/// fichier entre-temps, une usine à gaz pour moins d'une
/// demi-seconde bornée.
pub const RETRY_DELAYS_AFTER_STOP_MS: &[u64] = &[0, 50, 100, 150, 150];

/// Budget total de pauses des réessais après arrêt.
pub fn retry_pause_budget_ms() -> u64 {
    RETRY_DELAYS_AFTER_STOP_MS.iter().sum()
}

/// Cause d'un échec de corbeille, pour une notice
/// différenciée au lieu d'un message générique. Le
/// mapping depuis un code système, une nature d'erreur
/// d'E/S ou un détail système est pur et testé
/// ([`classify_windows_shell_code`],
/// [`classify_io_error`], [`classify_system_detail`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrashFailureCause {
    /// Fichier verrouillé par un programme (libmpv ou un
    /// autre), accès refusé, ou lecture seule opposée
    /// par le système.
    LockedOrAccessDenied,
    /// Fichier absent au moment de l'appel (déplacé ou
    /// supprimé entre-temps).
    Missing,
    /// Chemin trop long (ou nom invalide) pour l'API
    /// système de la corbeille.
    PathTooLong,
    /// Toute autre cause : le code système, quand il est
    /// connu, est affiché tel quel dans la notice.
    OtherSystem(Option<i32>),
}

impl TrashFailureCause {
    /// Notice affichable telle quelle : cause nommée,
    /// fichier conservé, remède quand il en existe un.
    pub fn message_fr(self) -> String {
        match self {
            TrashFailureCause::LockedOrAccessDenied => {
                "Corbeille impossible : fichier verrouillé ou accès refusé (un autre programme l'utilise peut-être, ou il est en lecture seule) : fichier conservé, rien n'a été supprimé. Fermez le programme qui l'utilise, ou retirez l'attribut lecture seule, puis réessayez.".into()
            }
            TrashFailureCause::Missing => {
                "Corbeille impossible : fichier introuvable (déplacé ou supprimé entre-temps) : rien n'a été supprimé par Pandia.".into()
            }
            TrashFailureCause::PathTooLong => {
                "Corbeille impossible : chemin trop long ou invalide pour le système : fichier conservé, rien n'a été supprimé. Raccourcissez le chemin, par exemple en renommant un dossier parent ou en déplaçant le fichier plus près de la racine du disque, puis réessayez.".into()
            }
            TrashFailureCause::OtherSystem(Some(code)) => format!(
                "Corbeille impossible : le système a refusé le déplacement (code système {code}) : fichier conservé, rien n'a été supprimé."
            ),
            TrashFailureCause::OtherSystem(None) => {
                "Corbeille impossible : le système a refusé le déplacement (code système inconnu) : fichier conservé, rien n'a été supprimé.".into()
            }
        }
    }

    /// Même notice dans la langue de l'interface ; le
    /// français est celui de
    /// [`TrashFailureCause::message_fr`], strictement
    /// inchangé, et le code système est conservé tel quel.
    pub fn message_lang(self, lang_en: bool) -> String {
        if !lang_en {
            return self.message_fr();
        }
        match self {
            TrashFailureCause::LockedOrAccessDenied => {
                "Couldn't move to trash: the file is locked or access was denied (another program may be using it, or it may be read-only). The file was kept and nothing was deleted. Close the program using it, or clear the read-only attribute, then try again.".into()
            }
            TrashFailureCause::Missing => {
                "Couldn't move to trash: file not found (it may have been moved or deleted in the meantime). Pandia didn't delete anything.".into()
            }
            TrashFailureCause::PathTooLong => {
                "Couldn't move to trash: the path is too long or invalid for the system. The file was kept and nothing was deleted. Shorten the path, for example by renaming a parent folder or moving the file closer to the root of the drive, then try again.".into()
            }
            TrashFailureCause::OtherSystem(Some(code)) => format!(
                "Couldn't move to trash: the system refused to move it (system code {code}). The file was kept and nothing was deleted."
            ),
            TrashFailureCause::OtherSystem(None) => {
                "Couldn't move to trash: the system refused to move it (unknown system code). The file was kept and nothing was deleted.".into()
            }
        }
    }

    /// Arrêter la lecture puis réessayer a-t-il un sens ?
    /// Oui si le verrou libmpv est le suspect probable,
    /// ou si la cause est inconnue (elle peut être un
    /// verrou que le code ne nomme pas) : réessais courts
    /// bornés, puis reprise. Non si la cause est connue
    /// et insensible à l'arrêt (absent, chemin trop
    /// long) : refus sans couper la lecture.
    pub fn retryable_after_stop(self) -> bool {
        matches!(
            self,
            TrashFailureCause::LockedOrAccessDenied
                | TrashFailureCause::OtherSystem(_)
        )
    }

    /// Erreur classée pour l'ordre sûr de l'appelant :
    /// réessayable après arrêt = `Failed`, sinon
    /// `Refused` (lecture jamais coupée pour rien).
    pub fn into_trash_error(self) -> TrashError {
        if self.retryable_after_stop() {
            TrashError::Failed(self.message_fr())
        } else {
            TrashError::Refused(self.message_fr())
        }
    }

    /// Même classement, notice dans la langue de
    /// l'interface (voir [`TrashFailureCause::message_lang`]).
    pub fn into_trash_error_lang(self, lang_en: bool) -> TrashError {
        if self.retryable_after_stop() {
            TrashError::Failed(self.message_lang(lang_en))
        } else {
            TrashError::Refused(self.message_lang(lang_en))
        }
    }
}

/// Mapping pur d'un code de retour `SHFileOperationW`.
/// L'API shell rend tantôt des codes `DE_*` (0x71…0x87,
/// 0x402, 0x10000…), tantôt des codes Win32 bruts : les
/// deux familles connues sont reconnues, tout le reste
/// ressort en `OtherSystem` avec le code affiché.
/// L'annulation par l'utilisateur n'est pas jugée ici :
/// elle est portée par `fAnyOperationsAborted`, vérifié
/// avant ce mapping côté Windows.
pub fn classify_windows_shell_code(rc: i32) -> TrashFailureCause {
    match rc {
        // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION,
        // ERROR_LOCK_VIOLATION, DE_ACCESSDENIEDSRC.
        5 | 32 | 33 | 0x78 => TrashFailureCause::LockedOrAccessDenied,
        // ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND.
        // DE_INVALIDFILES (0x7B) n'est volontairement pas
        // ici : « source invalide » n'est pas une preuve
        // d'absence (le fichier peut être encore là, et
        // s'il est parti verify_outcome conclut déjà au
        // succès) — il ressort en autre code affiché.
        2 | 3 => TrashFailureCause::Missing,
        // ERROR_FILENAME_EXCED_RANGE, DE_PATHTOODEEP,
        // DE_FILENAMETOOLONG.
        206 | 0x79 | 0x7F => TrashFailureCause::PathTooLong,
        other => TrashFailureCause::OtherSystem(Some(other)),
    }
}

/// Mapping pur d'une erreur d'E/S (sonde ou
/// canonicalisation) : la nature std donne la cause, le
/// code brut ne sert qu'à l'affichage en cause inconnue
/// — les codes bruts Windows et Unix se recouvrent avec
/// des sens différents, on ne les interprète donc pas
/// ici. `InvalidFilename` sur un fichier qui existe
/// vaut chemin trop long (ou nom invalide, dit dans la
/// notice) : c'est le mapping std de
/// `ERROR_FILENAME_EXCED_RANGE` comme de
/// `ENAMETOOLONG`.
pub fn classify_io_error(
    kind: std::io::ErrorKind,
    raw_os_error: Option<i32>,
) -> TrashFailureCause {
    use std::io::ErrorKind;
    match kind {
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => {
            TrashFailureCause::LockedOrAccessDenied
        }
        ErrorKind::NotFound => TrashFailureCause::Missing,
        ErrorKind::InvalidFilename => TrashFailureCause::PathTooLong,
        _ => TrashFailureCause::OtherSystem(raw_os_error),
    }
}

/// Mapping pur d'un détail système textuel (`gio trash`
/// sous Linux : message localisé sur stderr, code de
/// sortie en repli). Mots-clés français et anglais des
/// trois causes connues ; non reconnu = `OtherSystem`
/// avec le code de sortie, l'appelant garde alors le
/// détail affiché à côté.
pub fn classify_system_detail(
    detail: &str,
    code: Option<i32>,
) -> TrashFailureCause {
    let detail = detail.to_lowercase();
    const LOCKED: &[&str] = &[
        "permission denied",
        "operation not permitted",
        "resource busy",
        "text file busy",
        "read-only file system",
        "accès refusé",
        "opération non permise",
        "ressource occupée",
        "système de fichiers en lecture seule",
    ];
    const MISSING: &[&str] = &[
        "no such file",
        "does not exist",
        "aucun fichier",
        "introuvable",
        "n'existe pas",
    ];
    const TOO_LONG: &[&str] = &[
        "file name too long",
        "filename too long",
        "nom de fichier trop long",
        "chemin trop long",
    ];
    if LOCKED.iter().any(|word| detail.contains(word)) {
        TrashFailureCause::LockedOrAccessDenied
    } else if MISSING.iter().any(|word| detail.contains(word)) {
        TrashFailureCause::Missing
    } else if TOO_LONG.iter().any(|word| detail.contains(word)) {
        TrashFailureCause::PathTooLong
    } else {
        TrashFailureCause::OtherSystem(code)
    }
}

// ---------------------------------------------------------------------
// Déplacement réel vers la corbeille.
// ---------------------------------------------------------------------

/// Échec du déplacement, classé pour l'ordre sûr de
/// l'appelant : seul `Failed` (verrou probable) justifie
/// d'arrêter la lecture puis de réessayer ; `Refused` et
/// `Cancelled` ne doivent rien interrompre.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrashError {
    /// Refus avant tout appel système (réseau, lecteur non
    /// fixe, fichier absent, système non pris en charge…).
    Refused(String),
    /// L'utilisateur a annulé dans le dialogue système
    /// (avertissement Windows de suppression définitive).
    Cancelled(String),
    /// L'appel système a échoué (verrou du fichier en
    /// lecture, droits…) : réessayable après arrêt.
    Failed(String),
}

impl TrashError {
    pub fn message(&self) -> &str {
        match self {
            TrashError::Refused(m) | TrashError::Cancelled(m) | TrashError::Failed(m) => m,
        }
    }
}

/// Verdict pur après une tentative : le résultat apparent
/// de l'appel système ne vaut que confronté à la présence
/// réelle du fichier.
/// - disparu prouvé : succès, quel qu'ait été le code
///   apparent (corbeille aboutie malgré un code d'erreur,
///   ou fichier parti entre-temps — rouvrir un absent
///   serait pire que nettoyer) ;
/// - succès apparent mais fichier toujours présent :
///   échec réessayable (`Failed`, verrou probable), jamais
///   un nettoyage de playlist/historique sur un fichier
///   qui existe encore ;
/// - succès apparent mais présence indéterminable : échec
///   aussi, on ne nettoie pas sur un doute ;
/// - échec apparent et fichier présent ou indéterminable :
///   l'échec d'origine, classe préservée (un refus ou une
///   annulation ne doit pas couper la lecture).
pub fn verify_outcome(
    apparent: Result<(), TrashError>,
    existence: Existence,
) -> Result<(), TrashError> {
    verify_outcome_lang(apparent, existence, false)
}

/// Même verdict, échec fabriqué ici dans la langue de
/// l'interface. Un échec d'origine garde son message :
/// sa langue a été choisie à sa création (variantes
/// `_lang` des fonctions qui le produisent).
pub fn verify_outcome_lang(
    apparent: Result<(), TrashError>,
    existence: Existence,
    lang_en: bool,
) -> Result<(), TrashError> {
    match (apparent, existence) {
        (_, Existence::Gone) => Ok(()),
        (Ok(()), Existence::Present) => Err(TrashError::Failed(if lang_en {
            "The trash reported success, but the file is still on disk: playlist and history were left unchanged".into()
        } else {
            "La corbeille a annoncé un succès, mais le fichier est toujours présent sur le disque : playlist et historique inchangés".into()
        })),
        (Ok(()), Existence::Unknown) => Err(TrashError::Failed(if lang_en {
            "Couldn't verify whether the file actually left the disk: to be safe, playlist and history were left unchanged".into()
        } else {
            "Impossible de vérifier si le fichier a bien quitté le disque : par prudence, playlist et historique inchangés".into()
        })),
        (Err(e), Existence::Present | Existence::Unknown) => Err(e),
    }
}

/// Dernière vérification avant nettoyage des listes,
/// côté appelant : seule une absence prouvée laisse
/// passer. Un fichier réapparu entre l'appel système et
/// ce contrôle (recréé par un autre programme) n'est
/// surtout pas re-supprimé : c'est un échec, la lecture
/// reprend et les listes restent intactes.
pub fn confirm_gone(existence: Existence) -> Result<(), TrashError> {
    confirm_gone_lang(existence, false)
}

/// Même dernière vérification, échec éventuel dans la
/// langue de l'interface.
pub fn confirm_gone_lang(
    existence: Existence,
    lang_en: bool,
) -> Result<(), TrashError> {
    verify_outcome_lang(Ok(()), existence, lang_en)
}

/// Déplace `path` vers la corbeille du système. Ne fait
/// jamais de suppression définitive silencieuse : en cas
/// de doute (réseau, lecteur non fixe, lien, dossier),
/// refuse et laisse le fichier intact. Le résultat
/// apparent est toujours confronté à la présence réelle
/// du fichier ([`verify_outcome`]) : un succès annoncé
/// avec le fichier encore là ressort en échec, et un
/// fichier déjà absent (parti entre la confirmation et
/// l'appel) ressort en succès puisque sa disparition est
/// prouvée — l'appelant peut nettoyer et passer au
/// suivant au lieu de rouvrir un absent.
pub fn move_to_trash(path: &Path) -> Result<(), TrashError> {
    move_to_trash_lang(path, false)
}

/// Même déplacement, refus/échec éventuel dans la langue
/// de l'interface : c'est ici que le message porté par
/// [`TrashError`] se fige, l'appelant y passe donc sa
/// langue d'interface.
pub fn move_to_trash_lang(
    path: &Path,
    lang_en: bool,
) -> Result<(), TrashError> {
    let apparent = move_to_trash_apparent(path, lang_en);
    verify_outcome_lang(apparent, probe_existence(path), lang_en)
}

/// Corbeille du fichier confirmé, et de lui seul :
/// l'identité capturée à l'ouverture de la modale est
/// revérifiée juste avant le déplacement, à chaque
/// tentative (premier essai et réessais après arrêt
/// libmpv). Fichier remplacé ou modifié entre-temps =
/// `Refused` avant tout appel système, rien n'est
/// supprimé ; à la première tentative, l'appelant
/// affiche la notice sans avoir touché à la lecture.
pub fn move_to_trash_verified(
    path: &Path,
    expected: &FileIdentity,
) -> Result<(), TrashError> {
    move_to_trash_verified_lang(path, expected, false)
}

/// Même corbeille vérifiée, refus/échec éventuel dans la
/// langue de l'interface (identité revérifiée comprise).
pub fn move_to_trash_verified_lang(
    path: &Path,
    expected: &FileIdentity,
    lang_en: bool,
) -> Result<(), TrashError> {
    verify_identity_lang(path, expected, lang_en)?;
    move_to_trash_lang(path, lang_en)
}

fn move_to_trash_apparent(path: &Path, lang_en: bool) -> Result<(), TrashError> {
    let facts = file_facts(path);
    if !facts.exists {
        return Err(TrashError::Refused(
            DeleteRefusal::Missing.message_lang(lang_en).to_string(),
        ));
    }
    if facts.is_symlink {
        return Err(TrashError::Refused(
            DeleteRefusal::Symlink.message_lang(lang_en).to_string(),
        ));
    }
    if !facts.is_file {
        return Err(TrashError::Refused(
            DeleteRefusal::NotAFile.message_lang(lang_en).to_string(),
        ));
    }
    #[cfg(windows)]
    {
        windows_move_to_trash(path, lang_en)
    }
    #[cfg(target_os = "linux")]
    {
        linux_move_to_trash(path, lang_en)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        let _ = path;
        Err(TrashError::Refused(
            DeleteRefusal::UnsupportedPlatform
                .message_lang(lang_en)
                .to_string(),
        ))
    }
}

#[cfg(target_os = "linux")]
fn linux_move_to_trash(path: &Path, lang_en: bool) -> Result<(), TrashError> {
    // gio trash = corbeille freedesktop, récupérable.
    // Aucun shell : le chemin part en argument unique.
    let output = std::process::Command::new("gio")
        .arg("trash")
        .arg("--")
        .arg(path)
        .output()
        .map_err(|e| {
            TrashError::Refused(if lang_en {
                format!(
                    "Trash unavailable (gio not found: {e}): the file was kept and nothing was deleted"
                )
            } else {
                format!(
                    "Corbeille indisponible (gio introuvable : {e}) : fichier conservé, rien n'a été supprimé"
                )
            })
        })?;
    // Succès apparent seulement : move_to_trash revérifie
    // que le fichier a bien disparu (verify_outcome).
    if output.status.success() {
        return Ok(());
    }
    let full_detail = String::from_utf8_lossy(&output.stderr);
    let detail: String = full_detail.trim().chars().take(200).collect();
    // Notice différenciée selon la cause reconnue dans le
    // détail système complet (l'affichage, lui, est
    // borné) ; cause inconnue = code de sortie affiché,
    // détail système gardé à côté s'il existe. Absent et
    // chemin trop long ressortent en refus (arrêter la
    // lecture n'y changerait rien).
    let cause = classify_system_detail(&full_detail, output.status.code());
    match cause {
        TrashFailureCause::OtherSystem(_) if !detail.is_empty() => {
            Err(TrashError::Failed(if lang_en {
                format!(
                    "{} System detail: {detail}",
                    cause.message_lang(lang_en)
                )
            } else {
                format!(
                    "{} Détail système : {detail}",
                    cause.message_lang(lang_en)
                )
            }))
        }
        _ => Err(cause.into_trash_error_lang(lang_en)),
    }
}

// --- Windows : SHFileOperationW, FOF_ALLOWUNDO ---

/// `FO_DELETE` : suppression (vers la corbeille si
/// `FOF_ALLOWUNDO` est posé).
pub const FO_DELETE: u32 = 0x0003;
/// `FOF_SILENT` : pas de fenêtre de progression.
pub const FOF_SILENT: u16 = 0x0004;
/// `FOF_ALLOWUNDO` : corbeille, opération récupérable.
/// Sans lui, `FO_DELETE` serait définitif : il est
/// toujours posé, c'est le cœur du morceau.
pub const FOF_ALLOWUNDO: u16 = 0x0040;
/// `FOF_NOERRORUI` : pas de dialogue d'erreur système,
/// Pandia affiche son propre message clair.
pub const FOF_NOERRORUI: u16 = 0x0400;
/// `FOF_WANTNUKEWARNING` : si Windows ne peut pas
/// recycler, il avertit avant le définitif. Posé sans
/// `FOF_NOCONFIRMATION` (0x0010, volontairement absent)
/// pour que cet avertissement reste annulable.
pub const FOF_WANTNUKEWARNING: u16 = 0x4000;

/// Drapeaux exacts de l'appel : corbeille silencieuse,
/// avertissement si le définitif menace, jamais de
/// confirmation supprimée en douce.
pub const WINDOWS_TRASH_FLAGS: u16 =
    FOF_ALLOWUNDO | FOF_SILENT | FOF_NOERRORUI | FOF_WANTNUKEWARNING;

/// Normalise un chemin Windows absolu pour
/// `SHFileOperationW` : préfixe verbatim `\\?\` retiré
/// (l'API shell ne l'aime pas), séparateurs `/` convertis,
/// UNC et racines de lecteur refusés. Pur et testable
/// hors Windows. `None` = ne pas appeler l'API.
pub fn normalize_windows_trash_path(path: &str) -> Option<String> {
    let path = path.trim();
    if is_verbatim_unc(path) {
        return None; // UNC verbatim : réseau, pas de corbeille garantie.
    }
    // Verbatim de lecteur : préfixe retiré, l'API shell le
    // rejette même sous MAX_PATH. Un verbatim qui n'est ni
    // lecteur ni UNC (\\?\Volume{…}\…) tombe sur le refus
    // « commence par \\ » ci-dessous.
    let rest = verbatim_drive_rest(path).unwrap_or(path);
    if rest.starts_with("\\\\") || rest.starts_with("//") {
        return None;
    }
    let bytes = rest.as_bytes();
    // Lecteur local « X:\… » ou « X:/… » uniquement.
    if bytes.len() < 4
        || !bytes[0].is_ascii_alphabetic()
        || bytes[1] != b':'
        || !matches!(bytes[2], b'\\' | b'/')
    {
        return None;
    }
    let normalized = rest.replace('/', "\\");
    // Racine ou dossier (séparateur final) : refusé.
    raw_file_name(&normalized)?;
    if normalized[3..].trim_matches('\\').is_empty() {
        return None;
    }
    Some(normalized)
}

#[cfg(windows)]
fn windows_move_to_trash(path: &Path, lang_en: bool) -> Result<(), TrashError> {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;

    // Chemin absolu d'abord : un relatif dépendrait du
    // dossier courant, que l'API shell ne connaît pas.
    // canonicalize rend un verbatim \\?\C:\… que
    // normalize_windows_trash_path ramène en C:\… .
    let absolute = std::fs::canonicalize(path).map_err(|e| {
        // Cause différenciée, refus : couper la lecture ne
        // rendrait pas le chemin lisible.
        TrashError::Refused(
            classify_io_error(e.kind(), e.raw_os_error())
                .message_lang(lang_en),
        )
    })?;
    let normalized = normalize_windows_trash_path(&absolute.to_string_lossy())
        .ok_or_else(|| TrashError::Refused(
            DeleteRefusal::NetworkPath.message_lang(lang_en).to_string(),
        ))?;
    // Filet pour les chemins dont l'éligibilité ne pouvait
    // pas connaître l'absolu (relatif) : l'API shell est
    // limitée à MAX_PATH et rejette \\?\, on refuse donc
    // proprement avant l'appel plutôt que de le laisser
    // échouer en opaque. Refus = lecture non coupée.
    if windows_shell_path_too_long(&normalized) {
        return Err(TrashError::Refused(
            DeleteRefusal::PathTooLong.message_lang(lang_en).to_string(),
        ));
    }

    // Lecteur fixe seulement : sur amovible/réseau, la
    // corbeille n'est pas garantie. GetDriveTypeW chargé
    // dynamiquement, comme K32GetProcessMemoryInfo.
    let root: Vec<u16> = format!("{}:\\", &normalized[..1])
        .encode_utf16()
        .chain([0])
        .collect();
    let drive_type = unsafe {
        let kernel = libloading::Library::new("kernel32.dll").map_err(|e| {
            TrashError::Refused(if lang_en {
                format!(
                    "Couldn't check the drive ({e}): nothing was deleted"
                )
            } else {
                format!(
                    "Vérification du lecteur impossible ({e}) : rien n'a été supprimé"
                )
            })
        })?;
        let get_drive_type: libloading::Symbol<unsafe extern "system" fn(*const u16) -> u32> =
            kernel.get(b"GetDriveTypeW\0").map_err(|e| {
                TrashError::Refused(if lang_en {
                    format!(
                        "Couldn't check the drive ({e}): nothing was deleted"
                    )
                } else {
                    format!(
                        "Vérification du lecteur impossible ({e}) : rien n'a été supprimé"
                    )
                })
            })?;
        get_drive_type(root.as_ptr())
    };
    const DRIVE_FIXED: u32 = 3;
    if drive_type != DRIVE_FIXED {
        return Err(TrashError::Refused(if lang_en {
            "Removable or network drive: the Windows trash isn't guaranteed there, so deletion was refused to avoid losing the file permanently. Move the file to an internal drive, or delete it from File Explorer.".into()
        } else {
            "Lecteur amovible ou réseau : la corbeille Windows n'y est pas garantie, suppression refusée pour ne rien perdre définitivement. Déplacez le fichier sur un disque interne ou supprimez-le depuis l'Explorateur.".into()
        }));
    }

    #[repr(C)]
    struct ShFileOpStructW {
        hwnd: *mut c_void,
        w_func: u32,
        p_from: *const u16,
        p_to: *const u16,
        f_flags: u16,
        f_any_operations_aborted: i32,
        h_name_mappings: *mut c_void,
        lpsz_progress_title: *const u16,
    }
    // Disposition shellapi.h en 64 bits : une dérive ici
    // corromprait l'appel, elle doit casser la compilation.
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(std::mem::size_of::<ShFileOpStructW>() == 56);

    // pFrom : chemin terminé par DEUX zéros (liste de
    // chemins terminée par une chaîne vide).
    let from: Vec<u16> = std::ffi::OsStr::new(&normalized)
        .encode_wide()
        .chain([0, 0])
        .collect();
    let mut op = ShFileOpStructW {
        hwnd: std::ptr::null_mut(),
        w_func: FO_DELETE,
        p_from: from.as_ptr(),
        p_to: std::ptr::null(),
        f_flags: WINDOWS_TRASH_FLAGS,
        f_any_operations_aborted: 0,
        h_name_mappings: std::ptr::null_mut(),
        lpsz_progress_title: std::ptr::null(),
    };
    // shell32 introuvable = refus, pas un échec
    // réessayable : arrêter la lecture ne le ferait pas
    // apparaître, elle reste inchangée.
    let rc = unsafe {
        let shell = libloading::Library::new("shell32.dll").map_err(|e| {
            TrashError::Refused(if lang_en {
                format!(
                    "Windows trash unavailable (shell32: {e}): the file was kept and nothing was deleted"
                )
            } else {
                format!(
                    "Corbeille Windows indisponible (shell32 : {e}) : fichier conservé, rien n'a été supprimé"
                )
            })
        })?;
        let sh_file_operation: libloading::Symbol<
            unsafe extern "system" fn(*mut ShFileOpStructW) -> i32,
        > = shell.get(b"SHFileOperationW\0").map_err(|e| {
            TrashError::Refused(if lang_en {
                format!(
                    "Windows trash unavailable (SHFileOperationW: {e}): the file was kept and nothing was deleted"
                )
            } else {
                format!(
                    "Corbeille Windows indisponible (SHFileOperationW : {e}) : fichier conservé, rien n'a été supprimé"
                )
            })
        })?;
        sh_file_operation(&mut op)
    };
    // Résultat apparent seulement : move_to_trash confronte
    // ce verdict à la présence réelle du fichier
    // (verify_outcome, sonde verbatim si sûre). Un code 0
    // avec le fichier encore là ressortira en échec, et un
    // code d'erreur avec le fichier parti en succès.
    if op.f_any_operations_aborted != 0 {
        return Err(TrashError::Cancelled(if lang_en {
            "Deletion cancelled: the file was kept".into()
        } else {
            "Suppression annulée : le fichier est conservé".into()
        }));
    }
    if rc == 0 {
        return Ok(());
    }
    // Notice différenciée selon le code shell/Win32
    // (verrouillé/accès refusé, absent, chemin trop long,
    // autre code affiché) ; absent et chemin trop long
    // ressortent en refus, sans arrêter la lecture pour
    // des réessais qui n'y changeraient rien.
    Err(classify_windows_shell_code(rc).into_trash_error_lang(lang_en))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts_ok() -> FileFacts {
        FileFacts { exists: true, is_file: true, is_symlink: false, readonly: false }
    }

    #[test]
    fn eligible_fichier_local_existant() {
        let c = eligibility(true, Some(r"D:\Films\Mon Film 2024.mkv"), facts_ok())
            .expect("éligible");
        assert_eq!(c.file_name, "Mon Film 2024.mkv");
        assert_eq!(c.path, r"D:\Films\Mon Film 2024.mkv");
        let c = eligibility(true, Some("/films/épisode.mp4"), facts_ok()).unwrap();
        assert_eq!(c.file_name, "épisode.mp4");
    }

    #[test]
    fn historique_sans_media_memes_refus() {
        // Cahier §4 : corbeille depuis l'historique, fichier
        // pas forcément en cours. Local existant éligible,
        // flux/réseau/absent/lien refusés comme le courant.
        let c = eligibility_history(r"D:\Films\Ancien.mkv", facts_ok())
            .expect("éligible hors lecture");
        assert_eq!(c.file_name, "Ancien.mkv");
        assert_eq!(
            eligibility_history("https://exemple.test/f.mkv", facts_ok()),
            Err(DeleteRefusal::RemoteStream));
        assert_eq!(
            eligibility_history(r"\\nas\films\f.mkv", facts_ok()),
            Err(DeleteRefusal::NetworkPath));
        assert_eq!(
            eligibility_history(r"D:\absent.mkv", FileFacts::default()),
            Err(DeleteRefusal::Missing));
        assert_eq!(
            eligibility_history(
                r"D:\lien.mkv",
                FileFacts { exists: true, is_file: true, is_symlink: true, readonly: false }),
            Err(DeleteRefusal::Symlink));
    }

    #[test]
    fn refus_sans_media_flux_reseau_absent_dossier_lien() {
        assert_eq!(
            eligibility(false, Some(r"D:\a.mkv"), facts_ok()),
            Err(DeleteRefusal::NoMedia)
        );
        assert_eq!(eligibility(true, None, facts_ok()), Err(DeleteRefusal::NoCurrentFile));
        assert_eq!(eligibility(true, Some("  "), facts_ok()), Err(DeleteRefusal::NoCurrentFile));
        for url in [
            "https://exemple.test/film.mkv",
            "http://exemple.test/v",
            "rtsp://exemple.test/v",
            "dvd://1",
            "-",
        ] {
            assert_eq!(
                eligibility(true, Some(url), facts_ok()),
                Err(DeleteRefusal::RemoteStream),
                "{url}"
            );
        }
        for unc in [r"\\serveur\partage\film.mkv", "//serveur/partage/film.mkv"] {
            assert_eq!(
                eligibility(true, Some(unc), facts_ok()),
                Err(DeleteRefusal::NetworkPath),
                "{unc}"
            );
        }
        assert_eq!(
            eligibility(true, Some(r"D:\absent.mkv"), FileFacts::default()),
            Err(DeleteRefusal::Missing)
        );
        assert_eq!(
            eligibility(
                true,
                Some(r"D:\Films"),
                FileFacts { exists: true, is_file: false, is_symlink: false, readonly: false }
            ),
            Err(DeleteRefusal::NotAFile)
        );
        assert_eq!(
            eligibility(
                true,
                Some(r"D:\lien.mkv"),
                FileFacts { exists: true, is_file: true, is_symlink: true, readonly: false }
            ),
            Err(DeleteRefusal::Symlink)
        );
        assert_eq!(
            eligibility(true, Some(r"D:\Films\"), facts_ok()),
            Err(DeleteRefusal::NoFileName)
        );
        // Chaque refus a un message affichable non vide.
        for r in [
            DeleteRefusal::NoMedia,
            DeleteRefusal::NoCurrentFile,
            DeleteRefusal::RemoteStream,
            DeleteRefusal::NetworkPath,
            DeleteRefusal::Missing,
            DeleteRefusal::NotAFile,
            DeleteRefusal::Symlink,
            DeleteRefusal::NoFileName,
            DeleteRefusal::PathTooLong,
            DeleteRefusal::UnsupportedPlatform,
        ] {
            assert!(!r.message_fr().is_empty());
        }
    }

    #[test]
    fn confirmation_nomme_le_fichier_et_la_corbeille() {
        let msg = confirmation_message("Mon Film 2024.mkv", false);
        assert!(msg.contains("Mon Film 2024.mkv"), "{msg}");
        assert!(msg.contains("corbeille"), "{msg}");
        assert!(msg.contains("récupérer"), "{msg}");
        assert!(msg.contains("pas une suppression définitive"), "{msg}");
        // Sans lecture seule, aucun avertissement parasite.
        assert!(!msg.contains("lecture seule"), "{msg}");
        // Nom piégé : contrôles et inversion de direction
        // neutralisés avant affichage.
        let msg = confirmation_message("film\u{202e}gpj.mkv\n", false);
        assert!(!msg.contains('\u{202e}'), "{msg:?}");
        assert!(!msg.contains('\n'), "{msg:?}");
    }

    #[test]
    fn confirmation_anglaise_nom_jamais_traduit() {
        let msg = confirmation_message_lang("Mon Film 2024.mkv", true, true);
        assert!(msg.contains("Mon Film 2024.mkv"), "{msg}");
        assert!(msg.contains("moved to the trash"), "{msg}");
        assert!(msg.contains("not a permanent deletion"), "{msg}");
        assert!(msg.contains("read-only"), "{msg}");
        assert!(!msg.contains("corbeille"), "{msg}");
        // Français strictement inchangé par la variante.
        assert_eq!(confirmation_message_lang("a.mkv", false, false),
                   confirmation_message("a.mkv", false));
    }

    #[test]
    fn lecture_seule_signalee_dans_la_modale_sans_refus_ni_forcage() {
        // Éligible malgré la lecture seule : pas un refus,
        // le candidat la porte jusqu'à la confirmation.
        let mut facts = facts_ok();
        facts.readonly = true;
        let candidate =
            eligibility(true, Some(r"D:\Films\protégé.mkv"), facts)
                .expect("lecture seule éligible, pas refusée");
        assert!(candidate.readonly);
        assert!(!eligibility(true, Some(r"D:\Films\a.mkv"), facts_ok())
            .unwrap()
            .readonly);
        // La modale signale, prévient que Windows peut
        // refuser et que rien ne sera forcé.
        let msg = confirmation_message(&candidate.file_name, candidate.readonly);
        assert!(msg.contains("protégé.mkv"), "{msg}");
        assert!(msg.contains("en lecture seule"), "{msg}");
        assert!(msg.contains("Windows peut refuser"), "{msg}");
        assert!(msg.contains("ne forcera rien"), "{msg}");
        assert!(
            msg.contains("l'attribut lecture seule ne sera pas retiré"),
            "{msg}"
        );
        // Le message de base reste présent en entier.
        assert!(msg.contains("récupérer"), "{msg}");
        assert!(msg.contains("pas une suppression définitive"), "{msg}");
    }

    #[test]
    fn echec_mapping_pur_codes_shell_windows() {
        // Verrouillé / accès refusé : Win32 et DE_*.
        for rc in [5, 32, 33, 0x78] {
            assert_eq!(
                classify_windows_shell_code(rc),
                TrashFailureCause::LockedOrAccessDenied,
                "code {rc}"
            );
        }
        // Absent.
        for rc in [2, 3] {
            assert_eq!(
                classify_windows_shell_code(rc),
                TrashFailureCause::Missing,
                "code {rc}"
            );
        }
        // Chemin trop long.
        for rc in [206, 0x79, 0x7F] {
            assert_eq!(
                classify_windows_shell_code(rc),
                TrashFailureCause::PathTooLong,
                "code {rc}"
            );
        }
        // Autre code : conservé pour affichage, y compris
        // les DE_* non différenciés (dont DE_INVALIDFILES,
        // pas une preuve d'absence) et les négatifs.
        for rc in [0x71, 0x7B, 0x402, 0x10000, 87, -1] {
            assert_eq!(
                classify_windows_shell_code(rc),
                TrashFailureCause::OtherSystem(Some(rc)),
                "code {rc}"
            );
        }
    }

    #[test]
    fn echec_mapping_pur_io_et_detail_systeme() {
        use std::io::ErrorKind;
        assert_eq!(
            classify_io_error(ErrorKind::PermissionDenied, Some(5)),
            TrashFailureCause::LockedOrAccessDenied
        );
        assert_eq!(
            classify_io_error(ErrorKind::ReadOnlyFilesystem, Some(30)),
            TrashFailureCause::LockedOrAccessDenied
        );
        assert_eq!(
            classify_io_error(ErrorKind::NotFound, Some(2)),
            TrashFailureCause::Missing
        );
        assert_eq!(
            classify_io_error(ErrorKind::InvalidFilename, Some(206)),
            TrashFailureCause::PathTooLong
        );
        // Nature inconnue : code brut gardé pour affichage,
        // jamais interprété (sens Windows/Unix différents).
        assert_eq!(
            classify_io_error(ErrorKind::Other, Some(1234)),
            TrashFailureCause::OtherSystem(Some(1234))
        );
        assert_eq!(
            classify_io_error(ErrorKind::Other, None),
            TrashFailureCause::OtherSystem(None)
        );
        // Détail gio, anglais et français.
        assert_eq!(
            classify_system_detail("gio: file:///x: Permission denied", Some(1)),
            TrashFailureCause::LockedOrAccessDenied
        );
        assert_eq!(
            classify_system_detail("Accès refusé", Some(1)),
            TrashFailureCause::LockedOrAccessDenied
        );
        assert_eq!(
            classify_system_detail("No such file or directory", Some(1)),
            TrashFailureCause::Missing
        );
        assert_eq!(
            classify_system_detail("fichier introuvable", Some(1)),
            TrashFailureCause::Missing
        );
        assert_eq!(
            classify_system_detail("File name too long", Some(1)),
            TrashFailureCause::PathTooLong
        );
        assert_eq!(
            classify_system_detail("nom de fichier trop long", Some(1)),
            TrashFailureCause::PathTooLong
        );
        assert_eq!(
            classify_system_detail("erreur inattendue", Some(7)),
            TrashFailureCause::OtherSystem(Some(7))
        );
        assert_eq!(
            classify_system_detail("", None),
            TrashFailureCause::OtherSystem(None)
        );
    }

    #[test]
    fn echec_notices_differenciees_et_classe_reessai() {
        // Chaque cause a sa notice, pas un générique.
        let locked = TrashFailureCause::LockedOrAccessDenied.message_fr();
        assert!(locked.contains("verrouillé ou accès refusé"), "{locked}");
        assert!(locked.contains("lecture seule"), "{locked}");
        assert!(locked.contains("rien n'a été supprimé"), "{locked}");
        let missing = TrashFailureCause::Missing.message_fr();
        assert!(missing.contains("introuvable"), "{missing}");
        assert!(missing.contains("rien n'a été supprimé"), "{missing}");
        let too_long = TrashFailureCause::PathTooLong.message_fr();
        assert!(too_long.contains("chemin trop long"), "{too_long}");
        assert!(too_long.contains("Raccourcissez le chemin"), "{too_long}");
        // Autre cause : code système affiché tel quel.
        let other = TrashFailureCause::OtherSystem(Some(0x402)).message_fr();
        assert!(other.contains("code système 1026"), "{other}");
        assert!(other.contains("rien n'a été supprimé"), "{other}");
        let unknown = TrashFailureCause::OtherSystem(None).message_fr();
        assert!(unknown.contains("code système inconnu"), "{unknown}");
        // Notices toutes distinctes.
        let notices = [&locked, &missing, &too_long, &other, &unknown];
        for (i, a) in notices.iter().enumerate() {
            for b in &notices[i + 1..] {
                assert_ne!(a, b);
            }
        }
        // Classe pour l'ordre sûr : verrou et inconnu
        // réessayables après arrêt (Failed), absent et
        // chemin trop long en refus sans couper la lecture.
        assert!(matches!(
            TrashFailureCause::LockedOrAccessDenied.into_trash_error(),
            TrashError::Failed(_)
        ));
        assert!(matches!(
            TrashFailureCause::OtherSystem(Some(87)).into_trash_error(),
            TrashError::Failed(_)
        ));
        assert!(matches!(
            TrashFailureCause::Missing.into_trash_error(),
            TrashError::Refused(_)
        ));
        assert!(matches!(
            TrashFailureCause::PathTooLong.into_trash_error(),
            TrashError::Refused(_)
        ));
        assert!(TrashFailureCause::LockedOrAccessDenied.retryable_after_stop());
        assert!(!TrashFailureCause::Missing.retryable_after_stop());
        assert!(!TrashFailureCause::PathTooLong.retryable_after_stop());
    }

    #[test]
    fn messages_anglais_refus_identite_causes_fr_inchange() {
        // Refus d'éligibilité : EN non vide, différent du
        // FR, et FR strictement inchangé (texte exact).
        for (refusal, fr) in [
            (DeleteRefusal::NoMedia, "Aucun fichier en cours à supprimer"),
            (DeleteRefusal::NoCurrentFile, "Aucun fichier en cours à supprimer"),
            (DeleteRefusal::RemoteStream, "Flux distant : rien à mettre à la corbeille"),
            (DeleteRefusal::NetworkPath, "Fichier sur le réseau : la corbeille Windows n'y est pas garantie, suppression refusée pour ne rien perdre définitivement"),
            (DeleteRefusal::Missing, "Fichier introuvable sur le disque : rien n'a été supprimé"),
            (DeleteRefusal::NotAFile, "Ce n'est pas un fichier : rien n'a été supprimé"),
            (DeleteRefusal::Symlink, "Lien symbolique : suppression refusée pour ne pas confondre le lien et le vrai fichier"),
            (DeleteRefusal::NoFileName, "Chemin sans nom de fichier : rien n'a été supprimé"),
            (DeleteRefusal::PathTooLong, "Chemin trop long pour la corbeille Windows (plus de 259 caractères, limite du système) : rien n'a été supprimé. Raccourcissez le chemin, par exemple en renommant un dossier parent ou en déplaçant le fichier plus près de la racine du disque, puis réessayez."),
            (DeleteRefusal::UnsupportedPlatform, "Corbeille non prise en charge sur ce système : rien n'a été supprimé"),
        ] {
            assert_eq!(refusal.message_fr(), fr);
            assert_eq!(refusal.message_lang(false), fr);
            let en = refusal.message_lang(true);
            assert!(!en.is_empty(), "{refusal:?}");
            assert_ne!(en, fr, "{refusal:?}");
            assert!(!en.contains("supprimé"), "{en}");
        }
        // La limite système reste dite en anglais.
        assert!(DeleteRefusal::PathTooLong
            .message_lang(true)
            .contains("259"));

        // Changement d'identité pendant la modale.
        for (change, fr) in [
            (IdentityChange::CanonicalPath, "Le fichier a changé depuis l'ouverture de la confirmation (son chemin réel n'est plus le même) : suppression annulée, rien n'a été supprimé"),
            (IdentityChange::Size, "Le fichier a changé depuis l'ouverture de la confirmation (sa taille a changé, il a été modifié ou remplacé) : suppression annulée, rien n'a été supprimé"),
            (IdentityChange::Modified, "Le fichier a changé depuis l'ouverture de la confirmation (sa date de modification a changé, il a été modifié ou remplacé) : suppression annulée, rien n'a été supprimé"),
            (IdentityChange::VolumeOrIndex, "Le fichier a changé depuis l'ouverture de la confirmation (ce n'est plus le même fichier sur le disque, il a été remplacé) : suppression annulée, rien n'a été supprimé"),
            (IdentityChange::IndexUnavailable, "Impossible de vérifier que c'est toujours le même fichier depuis l'ouverture de la confirmation : suppression annulée, rien n'a été supprimé"),
            (IdentityChange::Unreadable, "Le fichier a changé ou disparu depuis l'ouverture de la confirmation : suppression annulée, rien n'a été supprimé"),
        ] {
            assert_eq!(change.message_fr(), fr);
            assert_eq!(change.message_lang(false), fr);
            let en = change.message_lang(true);
            assert!(!en.is_empty(), "{change:?}");
            assert_ne!(en, fr, "{change:?}");
            assert!(en.contains("nothing was deleted"), "{en}");
        }

        // Causes d'échec : code système conservé tel quel.
        for (cause, fr) in [
            (TrashFailureCause::LockedOrAccessDenied, "Corbeille impossible : fichier verrouillé ou accès refusé (un autre programme l'utilise peut-être, ou il est en lecture seule) : fichier conservé, rien n'a été supprimé. Fermez le programme qui l'utilise, ou retirez l'attribut lecture seule, puis réessayez."),
            (TrashFailureCause::Missing, "Corbeille impossible : fichier introuvable (déplacé ou supprimé entre-temps) : rien n'a été supprimé par Pandia."),
            (TrashFailureCause::PathTooLong, "Corbeille impossible : chemin trop long ou invalide pour le système : fichier conservé, rien n'a été supprimé. Raccourcissez le chemin, par exemple en renommant un dossier parent ou en déplaçant le fichier plus près de la racine du disque, puis réessayez."),
            (TrashFailureCause::OtherSystem(Some(0x402)), "Corbeille impossible : le système a refusé le déplacement (code système 1026) : fichier conservé, rien n'a été supprimé."),
            (TrashFailureCause::OtherSystem(None), "Corbeille impossible : le système a refusé le déplacement (code système inconnu) : fichier conservé, rien n'a été supprimé."),
        ] {
            assert_eq!(cause.message_fr(), fr);
            assert_eq!(cause.message_lang(false), fr);
            let en = cause.message_lang(true);
            assert!(!en.is_empty(), "{cause:?}");
            assert_ne!(en, fr, "{cause:?}");
            assert!(!en.contains("supprimé"), "{en}");
            // La classe réessai/refus ne dépend pas de la langue,
            // et le français porté par TrashError est inchangé.
            assert_eq!(
                cause.into_trash_error_lang(false).message(),
                cause.into_trash_error().message()
            );
            assert_eq!(
                cause.into_trash_error_lang(true).message(),
                en.as_str()
            );
        }
        assert!(TrashFailureCause::OtherSystem(Some(0x402))
            .message_lang(true)
            .contains("system code 1026"));
        assert!(matches!(
            TrashFailureCause::LockedOrAccessDenied.into_trash_error_lang(true),
            TrashError::Failed(_)
        ));
        assert!(matches!(
            TrashFailureCause::Missing.into_trash_error_lang(true),
            TrashError::Refused(_)
        ));
    }

    #[test]
    fn erreurs_portees_par_trash_error_dans_la_langue_demandee() {
        // Échecs fabriqués par verify_outcome/confirm_gone :
        // EN différent du FR, FR inchangé.
        for existence in [Existence::Present, Existence::Unknown] {
            let fr = confirm_gone(existence).unwrap_err();
            let fr_lang = confirm_gone_lang(existence, false).unwrap_err();
            let en = confirm_gone_lang(existence, true).unwrap_err();
            assert_eq!(fr_lang.message(), fr.message());
            assert!(!en.message().is_empty());
            assert_ne!(en.message(), fr.message());
            assert!(matches!(en, TrashError::Failed(_)));
            let en_outcome =
                verify_outcome_lang(Ok(()), existence, true).unwrap_err();
            assert_eq!(en_outcome.message(), en.message());
        }
        // Capture d'identité d'un absent : refus dit dans
        // la langue demandée, français inchangé.
        let absent = Path::new("pandia-trash-absent-pour-test-langue.mkv");
        let fr = capture_identity(absent).unwrap_err();
        let fr_lang = capture_identity_lang(absent, false).unwrap_err();
        let en = capture_identity_lang(absent, true).unwrap_err();
        assert_eq!(fr_lang.message(), fr.message());
        assert_ne!(en.message(), fr.message());
        assert!(en.message().contains("file not found"), "{}", en.message());
        assert!(matches!(en, TrashError::Refused(_)));
    }

    #[test]
    fn confirmation_focus_initial_annuler_entree_espace_annulent() {
        // Ouverture : Annuler focalisé, Entrée ou Espace
        // immédiats annulent, jamais de confirmation par
        // réflexe.
        for name in ["Return", " "] {
            let mut confirm = DeleteConfirm::new();
            assert_eq!(confirm.focus(), DeleteConfirmFocus::Cancel);
            assert!(!confirm.trash_focused());
            assert_eq!(
                confirm.handle_key(DeleteConfirmKey::from_name(name, false, false)),
                DeleteConfirmOutcome::Cancel,
                "{name:?} immédiat = annule"
            );
        }
    }

    #[test]
    fn confirmation_tab_maj_tab_fleches_basculent() {
        let mut confirm = DeleteConfirm::new();
        for (name, shift) in
            [("Tab", false), ("Tab", true), ("Right", false), ("Left", false)]
        {
            let before = confirm.focus();
            assert_eq!(
                confirm.handle_key(DeleteConfirmKey::from_name(name, shift, false)),
                DeleteConfirmOutcome::None,
                "{name} ne ferme pas"
            );
            assert_ne!(confirm.focus(), before, "{name} bascule le focus");
        }
        // Quatre bascules : retour sur Annuler.
        assert_eq!(confirm.focus(), DeleteConfirmFocus::Cancel);
    }

    #[test]
    fn confirmation_active_le_focalise_echap_annule_toujours() {
        // Corbeille focalisée : Entrée et Espace confirment.
        for name in ["Return", " "] {
            let mut confirm = DeleteConfirm::new();
            confirm.handle_key(DeleteConfirmKey::Tab { shift: false });
            assert!(confirm.trash_focused());
            assert_eq!(
                confirm.handle_key(DeleteConfirmKey::from_name(name, false, false)),
                DeleteConfirmOutcome::Confirm,
                "{name:?} sur le bouton focalisé confirme"
            );
        }
        // Échap annule quel que soit le focus.
        for focus_trash in [false, true] {
            let mut confirm = DeleteConfirm::new();
            if focus_trash {
                confirm.handle_key(DeleteConfirmKey::Right);
            }
            assert_eq!(
                confirm.handle_key(DeleteConfirmKey::Escape),
                DeleteConfirmOutcome::Cancel
            );
        }
        // Réouverture après un focus corbeille : reset sûr.
        let mut confirm = DeleteConfirm::new();
        confirm.handle_key(DeleteConfirmKey::Right);
        confirm.reset();
        assert_eq!(confirm.focus(), DeleteConfirmFocus::Cancel);
        assert_eq!(
            confirm.handle_key(DeleteConfirmKey::Activate),
            DeleteConfirmOutcome::Cancel
        );
    }

    #[test]
    fn confirmation_autres_touches_et_modificateurs_sans_effet() {
        let mut confirm = DeleteConfirm::new();
        confirm.handle_key(DeleteConfirmKey::Tab { shift: false });
        assert!(confirm.trash_focused());
        // Lettre, flèches verticales : avalées, focus gardé.
        for name in ["a", "Up", "Down", "Delete", "F1"] {
            assert_eq!(
                confirm.handle_key(DeleteConfirmKey::from_name(name, false, false)),
                DeleteConfirmOutcome::None,
                "{name}"
            );
            assert!(confirm.trash_focused(), "{name} ne déplace pas le focus");
        }
        // Ctrl/Alt/Meta + Entrée/Tab/flèche : rien ne se
        // passe, même corbeille focalisée.
        for name in ["Return", " ", "Tab", "Left", "Right"] {
            assert_eq!(
                DeleteConfirmKey::from_name(name, false, true),
                DeleteConfirmKey::Other,
                "modifié {name:?}"
            );
        }
        // Échap reste l'annulation même modifié.
        assert_eq!(
            DeleteConfirmKey::from_name("Escape", false, true),
            DeleteConfirmKey::Escape
        );
        assert_eq!(
            confirm.handle_key(DeleteConfirmKey::from_name("Escape", true, true)),
            DeleteConfirmOutcome::Cancel
        );
    }

    fn paths(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn plan_suivant_milieu_dernier_premier() {
        let pl = paths(&[r"D:\ep1.mkv", r"D:\ep2.mkv", r"D:\ep3.mkv"]);
        let plan = plan_after_delete(&pl, r"D:\ep2.mkv");
        assert_eq!(plan.remaining, paths(&[r"D:\ep1.mkv", r"D:\ep3.mkv"]));
        assert_eq!(plan.next_index, Some(1));
        assert_eq!(plan.next_path.as_deref(), Some(r"D:\ep3.mkv"));

        // Dernier supprimé : état vide propre, pas de rebouclage
        // sur ep1 même s'il reste dans la liste.
        let plan = plan_after_delete(&pl, r"D:\ep3.mkv");
        assert_eq!(plan.remaining, paths(&[r"D:\ep1.mkv", r"D:\ep2.mkv"]));
        assert_eq!(plan.next_index, None);
        assert_eq!(plan.next_path, None);

        let plan = plan_after_delete(&pl, r"D:\ep1.mkv");
        assert_eq!(plan.next_index, Some(0));
        assert_eq!(plan.next_path.as_deref(), Some(r"D:\ep2.mkv"));
    }

    #[test]
    fn plan_doublons_casse_et_absent_de_la_liste() {
        // Doublons du même fichier (casse/séparateurs) :
        // tous retirés, suivant = premier autre après.
        let pl = paths(&[r"D:\Film.mkv", r"d:/film.MKV", r"D:\autre.mkv"]);
        let plan = plan_after_delete(&pl, r"D:\FILM.mkv");
        assert_eq!(plan.remaining, paths(&[r"D:\autre.mkv"]));
        assert_eq!(plan.next_index, Some(0));

        // Fichier courant absent de la playlist (divergence) :
        // liste intacte, aucun suivant inventé, état vide.
        let pl = paths(&[r"D:\ep1.mkv"]);
        let plan = plan_after_delete(&pl, r"D:\hors-liste.mkv");
        assert_eq!(plan.remaining, pl);
        assert_eq!(plan.next_index, None);

        let plan = plan_after_delete(&[], r"D:\ep1.mkv");
        assert!(plan.remaining.is_empty());
        assert_eq!(plan.next_path, None);
    }

    #[test]
    fn indice_de_reprise_apres_echec() {
        let pl = paths(&[r"D:\ep1.mkv", r"D:\ep2.mkv"]);
        assert_eq!(recovery_index(&pl, r"d:/EP2.mkv"), Some(1));
        assert_eq!(recovery_index(&pl, r"D:\absent.mkv"), None);
    }

    #[test]
    fn chemin_windows_normalise_ou_refuse() {
        assert_eq!(
            normalize_windows_trash_path(r"D:\Films\a.mkv").as_deref(),
            Some(r"D:\Films\a.mkv")
        );
        assert_eq!(
            normalize_windows_trash_path(r"\\?\D:\Films\a.mkv").as_deref(),
            Some(r"D:\Films\a.mkv")
        );
        assert_eq!(
            normalize_windows_trash_path("D:/Films/a.mkv").as_deref(),
            Some(r"D:\Films\a.mkv")
        );
        assert_eq!(
            normalize_windows_trash_path("//?/D:/Films/a.mkv").as_deref(),
            Some(r"D:\Films\a.mkv")
        );
        for refuse in [
            r"\\serveur\partage\a.mkv",
            r"\\?\UNC\serveur\partage\a.mkv",
            "//?/UNC/serveur/partage/a.mkv",
            r"\\?\Volume{1234}\a.mkv",
            "//serveur/partage/a.mkv",
            r"D:\",
            r"D:\Films\",
            r"relatif\a.mkv",
            "/films/a.mkv",
            "",
        ] {
            assert_eq!(normalize_windows_trash_path(refuse), None, "{refuse}");
        }
    }

    #[test]
    fn drapeaux_windows_corbeille_jamais_definitive_en_silence() {
        assert_ne!(WINDOWS_TRASH_FLAGS & FOF_ALLOWUNDO, 0, "corbeille obligatoire");
        assert_ne!(WINDOWS_TRASH_FLAGS & FOF_WANTNUKEWARNING, 0);
        // FOF_NOCONFIRMATION (0x0010) volontairement absent :
        // l'avertissement de suppression définitive de
        // Windows doit rester annulable.
        assert_eq!(WINDOWS_TRASH_FLAGS & 0x0010, 0);
        assert_eq!(FO_DELETE, 3);
    }

    #[test]
    fn succes_apparent_verifie_contre_le_disque() {
        // Disparu prouvé : succès, même si l'appel système
        // a rendu un code d'erreur ou une annulation.
        assert_eq!(verify_outcome(Ok(()), Existence::Gone), Ok(()));
        assert_eq!(
            verify_outcome(
                Err(TrashError::Failed("code 5".into())),
                Existence::Gone
            ),
            Ok(())
        );
        assert_eq!(
            verify_outcome(
                Err(TrashError::Cancelled("annulé".into())),
                Existence::Gone
            ),
            Ok(())
        );
        // Succès annoncé mais fichier toujours là : échec
        // réessayable, message clair, aucun nettoyage.
        match verify_outcome(Ok(()), Existence::Present) {
            Err(TrashError::Failed(m)) => {
                assert!(m.contains("toujours présent"), "{m}");
                assert!(m.contains("inchangés"), "{m}");
            }
            other => panic!("présent après succès = échec : {other:?}"),
        }
        // Présence indéterminable : échec aussi, pas de
        // nettoyage sur un doute.
        assert!(matches!(
            verify_outcome(Ok(()), Existence::Unknown),
            Err(TrashError::Failed(_))
        ));
        // Échec apparent, fichier là ou doute : classe
        // d'origine préservée (refus/annulation ne coupent
        // pas la lecture).
        assert_eq!(
            verify_outcome(
                Err(TrashError::Refused("réseau".into())),
                Existence::Present
            ),
            Err(TrashError::Refused("réseau".into()))
        );
        assert_eq!(
            verify_outcome(
                Err(TrashError::Cancelled("annulé".into())),
                Existence::Unknown
            ),
            Err(TrashError::Cancelled("annulé".into()))
        );
        // Garde avant nettoyage côté appelant.
        assert_eq!(confirm_gone(Existence::Gone), Ok(()));
        assert!(confirm_gone(Existence::Present).is_err());
        assert!(confirm_gone(Existence::Unknown).is_err());
    }

    #[test]
    fn reessais_apres_arret_bornes_sous_500_ms() {
        assert!(retry_pause_budget_ms() <= 500, "{}", retry_pause_budget_ms());
        assert_eq!(retry_pause_budget_ms(), 450);
        // Premier réessai immédiat (verrou libéré vite après
        // stop), pauses ensuite croissantes, nombre d'appels
        // système borné.
        assert_eq!(RETRY_DELAYS_AFTER_STOP_MS.first(), Some(&0));
        assert!(RETRY_DELAYS_AFTER_STOP_MS.len() <= 5);
        assert!(RETRY_DELAYS_AFTER_STOP_MS
            .windows(2)
            .all(|w| w[0] <= w[1]));
    }

    #[test]
    fn chemin_trop_long_borne_max_path_utf16() {
        // 259 unités UTF-16 : accepté. 260 : refusé
        // (MAX_PATH = 260 zéro terminal compris).
        let base = r"D:\Films\";
        let ok = format!("{base}{}.mkv", "a".repeat(259 - base.len() - 4));
        assert_eq!(ok.encode_utf16().count(), 259);
        assert!(!windows_shell_path_too_long(&ok));
        let trop = format!("{ok}a");
        assert!(windows_shell_path_too_long(&trop));
        // Le préfixe verbatim ne compte pas et ne sauve pas
        // un chemin trop long pour l'API shell.
        assert!(!windows_shell_path_too_long(&format!(r"\\?\{ok}")));
        assert!(windows_shell_path_too_long(&format!(r"\\?\{trop}")));
        // Mesure UTF-16, pas octets ni caractères : un
        // emoji vaut 2 unités.
        let emoji = format!("{base}{}🎬.mkv", "a".repeat(259 - base.len() - 4 - 2));
        assert_eq!(emoji.encode_utf16().count(), 259);
        assert!(!windows_shell_path_too_long(&emoji));
        assert!(windows_shell_path_too_long(&format!("{emoji}a")));
        // Pas un chemin de lecteur absolu : pas jugé ici
        // (revérifié sur l'absolu canonique avant l'appel).
        assert!(!windows_shell_path_too_long(&"a".repeat(400)));
        assert!(!windows_shell_path_too_long(r"\\serveur\partage\a.mkv"));
    }

    #[test]
    fn eligibilite_chemin_trop_long_refuse_avant_confirmation() {
        let long = format!(r"D:\Films\{}.mkv", "a".repeat(260));
        // Corbeille shell Windows : refus explicite.
        assert_eq!(
            eligibility_inner(true, Some(&long), facts_ok(), true),
            Err(DeleteRefusal::PathTooLong)
        );
        let msg = DeleteRefusal::PathTooLong.message_fr();
        assert!(msg.contains("trop long"), "{msg}");
        assert!(msg.contains("259"), "{msg}");
        assert!(msg.contains("rien n'a été supprimé"), "{msg}");
        assert!(msg.contains("Raccourcissez"), "{msg}");
        // Linux (gio trash) : pas de limite MAX_PATH.
        assert!(eligibility_inner(true, Some(&long), facts_ok(), false).is_ok());
        // Verbatim trop long : même refus, le préfixe ne
        // passe pas l'API shell.
        let verbatim_long = format!(r"\\?\{long}");
        assert_eq!(
            eligibility_inner(true, Some(&verbatim_long), facts_ok(), true),
            Err(DeleteRefusal::PathTooLong)
        );
    }

    #[test]
    fn eligibilite_verbatim_local_normalise_reseau_refuse() {
        // Verbatim de lecteur : éligible, candidat sans
        // préfixe (playlist/historique et API shell voient
        // le chemin ordinaire).
        let c = eligibility_inner(
            true,
            Some(r"\\?\D:\Films\a.mkv"),
            facts_ok(),
            true,
        )
        .expect("verbatim local éligible");
        assert_eq!(c.path, r"D:\Films\a.mkv");
        assert_eq!(c.file_name, "a.mkv");
        let c = eligibility_inner(true, Some("//?/D:/Films/a.mkv"), facts_ok(), true)
            .expect("verbatim barres obliques éligible");
        assert_eq!(c.path, "D:/Films/a.mkv");
        // Verbatim UNC = réseau, refusé comme l'UNC ordinaire.
        for unc in [r"\\?\UNC\serveur\partage\a.mkv", "//?/UNC/serveur/partage/a.mkv"] {
            assert_eq!(
                eligibility_inner(true, Some(unc), facts_ok(), true),
                Err(DeleteRefusal::NetworkPath),
                "{unc}"
            );
        }
    }

    #[test]
    fn sonde_verbatim_seulement_quand_sure() {
        assert_eq!(
            verbatim_probe_path(r"D:\Films\a.mkv").as_deref(),
            Some(r"\\?\D:\Films\a.mkv")
        );
        assert_eq!(
            verbatim_probe_path("D:/Films/a.mkv").as_deref(),
            Some(r"\\?\D:\Films\a.mkv")
        );
        // Déjà verbatim : forme canonique rendue.
        assert_eq!(
            verbatim_probe_path(r"\\?\D:\Films\a.mkv").as_deref(),
            Some(r"\\?\D:\Films\a.mkv")
        );
        // Long chemin propre : la sonde lève MAX_PATH.
        let long = format!(r"D:\Films\{}.mkv", "a".repeat(300));
        assert_eq!(
            verbatim_probe_path(&long).as_deref(),
            Some(format!(r"\\?\{long}").as_str())
        );
        for refuse in [
            r"\\serveur\partage\a.mkv",
            r"\\?\UNC\serveur\partage\a.mkv",
            r"relatif\a.mkv",
            "/films/a.mkv",
            r"D:\Films\..\a.mkv",
            r"D:\Films\.\a.mkv",
            "",
        ] {
            assert_eq!(verbatim_probe_path(refuse), None, "{refuse}");
        }
    }

    #[test]
    fn sonde_existence_reelle() {
        let dir = std::env::temp_dir().join("pandia-neuf-test-trash-existence");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("film.mkv");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(probe_existence(&file), Existence::Present);
        assert_eq!(probe_existence(&dir), Existence::Present);
        assert_eq!(probe_existence(&dir.join("absent.mkv")), Existence::Gone);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(probe_existence(&file), Existence::Gone);
    }

    #[test]
    fn deplacement_absent_prouve_ok_dossier_refuse_sans_toucher() {
        let dir = std::env::temp_dir().join("pandia-neuf-test-trash");
        let _ = std::fs::create_dir_all(&dir);
        // Déjà absent : disparition prouvée, succès vérifié
        // (l'appelant nettoie et passe au suivant).
        let absent = dir.join("absent.mkv");
        assert_eq!(move_to_trash(&absent), Ok(()));
        match move_to_trash(&dir) {
            Err(TrashError::Refused(_)) => {}
            other => panic!("dossier devrait être refusé : {other:?}"),
        }
        assert!(dir.exists(), "le dossier de test ne doit pas bouger");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn faits_disque_reels() {
        let dir = std::env::temp_dir().join("pandia-neuf-test-trash-facts");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("film.mkv");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(
            file_facts(&file),
            FileFacts { exists: true, is_file: true, is_symlink: false, readonly: false }
        );
        assert_eq!(file_facts(&dir.join("absent.mkv")), FileFacts::default());
        #[cfg(unix)]
        {
            let link = dir.join("lien.mkv");
            let _ = std::fs::remove_file(&link);
            std::os::unix::fs::symlink(&file, &link).unwrap();
            assert!(file_facts(&link).is_symlink);
            assert!(matches!(
                move_to_trash(&link),
                Err(TrashError::Refused(_))
            ));
            assert!(link.exists() && file.exists());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn faits_disque_lecture_seule_reelle() {
        let dir =
            std::env::temp_dir().join("pandia-neuf-test-trash-readonly");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("protege.mkv");
        std::fs::write(&file, b"x").unwrap();
        assert!(!file_facts(&file).readonly);
        // Attribut lecture seule posé comme le ferait
        // l'Explorateur : détecté par la sonde d'ouverture,
        // candidat éligible et signalé, fichier intact.
        let mut permissions =
            std::fs::metadata(&file).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&file, permissions).unwrap();
        let facts = file_facts(&file);
        assert!(facts.exists && facts.is_file && facts.readonly);
        let candidate = eligibility(
            true,
            Some(&file.to_string_lossy()),
            facts,
        )
        .expect("lecture seule réelle éligible");
        assert!(candidate.readonly);
        assert!(confirmation_message(&candidate.file_name, candidate.readonly)
            .contains("en lecture seule"));
        assert_eq!(std::fs::read(&file).unwrap(), b"x");
        // Attribut retiré par le test seul (jamais par le
        // code de corbeille) pour pouvoir nettoyer, y
        // compris sous Windows.
        let mut permissions =
            std::fs::metadata(&file).unwrap().permissions();
        permissions.set_readonly(false);
        std::fs::set_permissions(&file, permissions).unwrap();
        assert!(!file_facts(&file).readonly);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn identity() -> FileIdentity {
        FileIdentity {
            canonical_path: r"D:\Films\a.mkv".into(),
            size: 1_234,
            modified: std::time::UNIX_EPOCH
                + std::time::Duration::from_secs(1_700_000_000),
            volume_and_index: Some((42, 987)),
        }
    }

    #[test]
    fn identite_comparaison_pure_chaque_champ() {
        let before = identity();
        assert_eq!(compare_identity(&before, &identity()), Ok(()));

        // Chaque champ différent, seul, annule.
        let mut after = identity();
        after.canonical_path = r"D:\Autres\a.mkv".into();
        assert_eq!(
            compare_identity(&before, &after),
            Err(IdentityChange::CanonicalPath)
        );
        let mut after = identity();
        after.size += 1;
        assert_eq!(
            compare_identity(&before, &after),
            Err(IdentityChange::Size)
        );
        let mut after = identity();
        after.modified += std::time::Duration::from_secs(1);
        assert_eq!(
            compare_identity(&before, &after),
            Err(IdentityChange::Modified)
        );
        // Remplacement parfait en surface (même chemin,
        // même taille, date restaurée) : l'index le trahit.
        let mut after = identity();
        after.volume_and_index = Some((42, 988));
        assert_eq!(
            compare_identity(&before, &after),
            Err(IdentityChange::VolumeOrIndex)
        );
        let mut after = identity();
        after.volume_and_index = Some((43, 987));
        assert_eq!(
            compare_identity(&before, &after),
            Err(IdentityChange::VolumeOrIndex)
        );
        // Index connu à la capture, perdu ensuite : on ne
        // peut plus prouver, annulation fermée.
        let mut after = identity();
        after.volume_and_index = None;
        assert_eq!(
            compare_identity(&before, &after),
            Err(IdentityChange::IndexUnavailable)
        );
        // Index inconnu à la capture : les autres champs
        // font foi, obtenu ensuite ou toujours inconnu.
        let mut before_sans_index = identity();
        before_sans_index.volume_and_index = None;
        assert_eq!(compare_identity(&before_sans_index, &identity()), Ok(()));
        assert_eq!(
            compare_identity(&before_sans_index, &after),
            Ok(())
        );
        // Chaque raison a un message clair d'annulation.
        for change in [
            IdentityChange::CanonicalPath,
            IdentityChange::Size,
            IdentityChange::Modified,
            IdentityChange::VolumeOrIndex,
            IdentityChange::IndexUnavailable,
            IdentityChange::Unreadable,
        ] {
            let msg = change.message_fr();
            assert!(msg.contains("suppression annulée"), "{msg}");
            assert!(msg.contains("rien n'a été supprimé"), "{msg}");
        }
    }

    #[test]
    fn identite_chemin_canonique_normalise() {
        assert_eq!(
            normalize_canonical_path(r"\\?\D:\Films\a.mkv"),
            r"D:\Films\a.mkv"
        );
        assert_eq!(
            normalize_canonical_path("//?/D:/Films/a.mkv"),
            r"D:\Films\a.mkv"
        );
        assert_eq!(
            normalize_canonical_path("D:/Films/a.mkv"),
            r"D:\Films\a.mkv"
        );
        // Unix : tel quel, le \ d'un nom n'est pas un
        // séparateur et ne doit pas être confondu.
        assert_eq!(
            normalize_canonical_path("/films/a\\b.mkv"),
            "/films/a\\b.mkv"
        );
        assert_eq!(
            normalize_canonical_path("/films/a.mkv"),
            "/films/a.mkv"
        );
    }

    #[test]
    fn identite_capture_reelle_et_inchangee() {
        let dir = std::env::temp_dir().join("pandia-neuf-test-trash-identity");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("film.mkv");
        std::fs::write(&file, b"contenu").unwrap();
        let captured = capture_identity(&file).expect("capture");
        assert_eq!(captured.size, 7);
        assert!(
            captured.canonical_path.ends_with("film.mkv"),
            "{}",
            captured.canonical_path
        );
        assert_eq!(
            captured.modified,
            std::fs::metadata(&file).unwrap().modified().unwrap()
        );
        // Unix : dev/ino toujours donnés par std.
        #[cfg(unix)]
        assert!(captured.volume_and_index.is_some());
        // Inchangé : recapture identique, revérification OK.
        assert_eq!(capture_identity(&file).unwrap(), captured);
        assert_eq!(verify_identity(&file, &captured), Ok(()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn identite_modifie_remplace_disparu_refuses() {
        let dir =
            std::env::temp_dir().join("pandia-neuf-test-trash-identity-changed");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("film.mkv");
        std::fs::write(&file, b"original").unwrap();
        let captured = capture_identity(&file).unwrap();

        // Modifié pendant la modale (taille changée).
        std::fs::write(&file, b"original rallonge").unwrap();
        match verify_identity(&file, &captured) {
            Err(TrashError::Refused(msg)) => {
                assert!(msg.contains("changé"), "{msg}");
                assert!(msg.contains("rien n'a été supprimé"), "{msg}");
            }
            other => panic!("modifié devrait être refusé : {other:?}"),
        }
        assert_eq!(
            std::fs::read(&file).unwrap(),
            b"original rallonge",
            "le fichier modifié n'est pas touché"
        );

        // Remplacé au même chemin par un autre contenu.
        std::fs::remove_file(&file).unwrap();
        std::fs::write(&file, b"autre film, autre taille").unwrap();
        assert!(matches!(
            verify_identity(&file, &captured),
            Err(TrashError::Refused(_))
        ));
        assert!(file.exists());

        // Disparu pendant la modale : refus aussi, jamais
        // un succès silencieux sur un autre état, et cause
        // différenciée (introuvable) plutôt que générique.
        std::fs::remove_file(&file).unwrap();
        match verify_identity(&file, &captured) {
            Err(TrashError::Refused(msg)) => {
                assert!(msg.contains("introuvable"), "{msg}");
            }
            other => panic!("disparu devrait être refusé : {other:?}"),
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corbeille_verifiee_identite_changee_ne_touche_a_rien() {
        let dir =
            std::env::temp_dir().join("pandia-neuf-test-trash-identity-move");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("film.mkv");
        std::fs::write(&file, b"confirme").unwrap();
        let captured = capture_identity(&file).unwrap();
        // Remplacement entre l'ouverture et la confirmation :
        // le déplacement vérifié refuse avant tout appel
        // système, le nouveau fichier reste en place.
        std::fs::write(&file, b"remplace pendant la modale").unwrap();
        match move_to_trash_verified(&file, &captured) {
            Err(TrashError::Refused(msg)) => {
                assert!(msg.contains("suppression annulée"), "{msg}");
            }
            other => panic!("remplacé devrait être refusé : {other:?}"),
        }
        assert_eq!(
            std::fs::read(&file).unwrap(),
            b"remplace pendant la modale"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn identite_capture_refus_absent_dossier_lien() {
        let dir =
            std::env::temp_dir().join("pandia-neuf-test-trash-identity-refus");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(matches!(
            capture_identity(&dir.join("absent.mkv")),
            Err(TrashError::Refused(_))
        ));
        assert!(matches!(
            capture_identity(&dir),
            Err(TrashError::Refused(_))
        ));
        #[cfg(unix)]
        {
            let file = dir.join("film.mkv");
            std::fs::write(&file, b"x").unwrap();
            let link = dir.join("lien.mkv");
            std::os::unix::fs::symlink(&file, &link).unwrap();
            assert!(matches!(
                capture_identity(&link),
                Err(TrashError::Refused(_))
            ));
            // Remplacé par un lien pendant la modale :
            // revérification refusée, cible intacte.
            let captured = capture_identity(&file).unwrap();
            let other = dir.join("autre.mkv");
            std::fs::write(&other, b"autre").unwrap();
            std::fs::remove_file(&file).unwrap();
            std::os::unix::fs::symlink(&other, &file).unwrap();
            assert!(matches!(
                verify_identity(&file, &captured),
                Err(TrashError::Refused(_))
            ));
            assert_eq!(std::fs::read(&other).unwrap(), b"autre");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
