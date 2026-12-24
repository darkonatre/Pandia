//! Lancement, installation et mise à jour façon IINA, adaptés
//! Windows — logique pure et testable, aucun accès disque,
//! registre ou réseau ici. Les effets de bord vivent dans
//! `packaging/install.ps1` / `packaging/uninstall.ps1`, qui
//! appliquent les plans décrits par ce module.
//!
//! Principes non négociables :
//! - installation par utilisateur, sans droits administrateur,
//!   dans `%LOCALAPPDATA%\Programs\PandiaNeuf` (identité
//!   séparée de l'ancien Pandia, canal séparé) ;
//! - associations de fichiers proposées, jamais forcées : on
//!   s'enregistre sous `HKCU` pour apparaître dans « Ouvrir
//!   avec » et dans les réglages Windows, on ne touche jamais
//!   à `UserChoice` (protégé par Windows) ni à `HKLM` ;
//! - aucune URL de mise à jour inventée : la constante est
//!   vide, la vérification reste désactivée tant qu'une URL
//!   n'est pas configurée explicitement ;
//! - suppression uniquement à l'intérieur du dossier
//!   `PandiaNeuf`, données utilisateur conservées par défaut.
//!
//! À brancher par l'appelant : `pub mod install;` dans
//! `lib.rs` (non fait ici, périmètre du morceau).

use std::cmp::Ordering;

// ------------------------------------------------------------------
// Identité
// ------------------------------------------------------------------

/// Nom interne (dossiers, clés de registre, mutex) : séparé de
/// l'ancien Pandia pour ne jamais mélanger les deux canaux.
pub const APP_NAME: &str = "PandiaNeuf";
/// Nom affiché à l'utilisateur.
pub const DISPLAY_NAME: &str = "Pandia";
/// Exécutable installé (le binaire Cargo `pandia-neuf.exe` est
/// renommé à l'installation).
pub const EXE_NAME: &str = "PandiaNeuf.exe";
/// libmpv embarquée, à côté de l'exécutable (voir `mpv.rs` :
/// premier candidat cherché dans le dossier de l'exe).
pub const LIBMPV_DLL: &str = "libmpv-2.dll";
/// Icône panda détourée (`.ico` multi-tailles à fournir dans le
/// paquet ; `panda.png` est la source détourée existante).
pub const ICON_FILE: &str = "panda.ico";
pub const PANDA_PNG: &str = "panda.png";
/// Entrée « Applications installées » de Windows, par
/// utilisateur : c'est elle qui donne nom, version, icône,
/// taille et bouton Désinstaller dans Paramètres. Toujours
/// `HKCU`, jamais `HKLM`, donc aucun droit administrateur.
pub const UNINSTALL_REGISTRY_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\PandiaNeuf";
/// Accent monochrome, aligné sur `theme::ACCENT`.
pub const ACCENT: u32 = 0xf2f2f2;
/// Largeur du mini-lecteur, alignée sur `layout::MINI_W`.
pub const MINI_W: f32 = 300.0;

// ------------------------------------------------------------------
// 1. Instance unique + associations de fichiers
// ------------------------------------------------------------------

/// Mutex par session utilisateur (`Local\`, jamais `Global\`) :
/// une seule instance par session Windows.
pub const SINGLE_INSTANCE_MUTEX: &str = r"Local\PandiaNeuf.SingleInstance";
/// Canal nommé par lequel une seconde invocation transmet ses
/// fichiers à l'instance déjà ouverte, puis se termine.
pub const SINGLE_INSTANCE_PIPE: &str = r"\\.\pipe\PandiaNeuf.Open";
const OPEN_PROTOCOL_HEADER: &str = "PANDIA-NEUF/1 OPEN";

/// État de l'instance éventuellement déjà lancée, sondé par
/// l'appelant (mutex + tentative de connexion au canal).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrimaryProbe {
    /// Personne : on devient l'instance principale.
    Free,
    /// Instance vivante et réactive : on lui transmet.
    Responsive,
    /// Instance présente mais muette : ne pas ouvrir un
    /// deuxième lecteur par-dessus, réessayer d'abord.
    Unresponsive,
    /// Mutex abandonné (instance précédente plantée) : on
    /// reprend la place proprement.
    Abandoned,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchDecision {
    /// Démarrer le lecteur et ouvrir ces fichiers.
    BecomePrimary { open: Vec<String> },
    /// Transmettre ces fichiers à l'instance ouverte (vide =
    /// simple retour au premier plan), puis quitter sans
    /// ouvrir de fenêtre.
    ForwardAndExit { open: Vec<String> },
    /// Attendre puis re-sonder ; ne jamais forcer une seconde
    /// instance pendant que la première vit encore.
    WaitAndRetry,
}

pub fn decide_launch(probe: PrimaryProbe, open: Vec<String>) -> LaunchDecision {
    match probe {
        PrimaryProbe::Free | PrimaryProbe::Abandoned => {
            LaunchDecision::BecomePrimary { open }
        }
        PrimaryProbe::Responsive => LaunchDecision::ForwardAndExit { open },
        PrimaryProbe::Unresponsive => LaunchDecision::WaitAndRetry,
    }
}

/// Encode une demande d'ouverture pour le canal nommé.
/// Protocole versionné, un chemin par ligne, `\` échappé :
/// les chemins Windows contenant espaces ou accents passent
/// tels quels. Liste vide = « reviens au premier plan ».
pub fn encode_open_request(paths: &[String]) -> Option<String> {
    let mut out = String::from(OPEN_PROTOCOL_HEADER);
    for p in paths {
        if p.is_empty() || p.contains('\0') {
            return None;
        }
        out.push('\n');
        for c in p.chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                _ => out.push(c),
            }
        }
    }
    Some(out)
}

/// Inverse d'`encode_open_request`. Tout message qui ne suit
/// pas le protocole est rejeté, jamais interprété à moitié.
pub fn decode_open_request(msg: &str) -> Option<Vec<String>> {
    let mut lines = msg.split('\n');
    if lines.next()? != OPEN_PROTOCOL_HEADER {
        return None;
    }
    let mut paths = Vec::new();
    for line in lines {
        if line.is_empty() || line.contains('\0') {
            return None;
        }
        let mut path = String::with_capacity(line.len());
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next()? {
                    '\\' => path.push('\\'),
                    'n' => path.push('\n'),
                    'r' => path.push('\r'),
                    _ => return None,
                }
            } else {
                path.push(c);
            }
        }
        paths.push(path);
    }
    Some(paths)
}

/// Arguments de ligne de commande -> fichiers à ouvrir.
/// Les options `--…` connues ou non sont ignorées ici (elles
/// appartiennent à l'appelant), tout le reste est un chemin
/// ou une URL transmis tel quel.
pub fn parse_open_args(args: &[String]) -> Vec<String> {
    args.iter()
        .filter(|a| !a.is_empty() && !a.starts_with("--"))
        .cloned()
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Audio,
    Playlist,
}

impl MediaKind {
    /// Un ProgID par famille, façon IINA/Windows : les
    /// extensions pointent vers lui, la commande d'ouverture
    /// n'existe qu'en un seul endroit.
    pub fn prog_id(self) -> &'static str {
        match self {
            MediaKind::Video => "PandiaNeuf.Video",
            MediaKind::Audio => "PandiaNeuf.Audio",
            MediaKind::Playlist => "PandiaNeuf.Playlist",
        }
    }
    pub fn description_fr(self) -> &'static str {
        match self {
            MediaKind::Video => "Vidéo Pandia",
            MediaKind::Audio => "Audio Pandia",
            MediaKind::Playlist => "Liste de lecture Pandia",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileAssociation {
    /// Extension avec point, en minuscules : `.mkv`.
    pub extension: &'static str,
    pub kind: MediaKind,
}

const fn fa(extension: &'static str, kind: MediaKind) -> FileAssociation {
    FileAssociation { extension, kind }
}

/// Extensions proposées dans « Ouvrir avec ». Proposées
/// seulement : le choix par défaut appartient à l'utilisateur
/// dans les réglages Windows, jamais à l'installeur.
pub const ASSOCIATIONS: &[FileAssociation] = &[
    fa(".mkv", MediaKind::Video),
    fa(".mp4", MediaKind::Video),
    fa(".m4v", MediaKind::Video),
    fa(".avi", MediaKind::Video),
    fa(".mov", MediaKind::Video),
    fa(".webm", MediaKind::Video),
    fa(".wmv", MediaKind::Video),
    fa(".flv", MediaKind::Video),
    fa(".ts", MediaKind::Video),
    fa(".m2ts", MediaKind::Video),
    fa(".mpg", MediaKind::Video),
    fa(".mpeg", MediaKind::Video),
    fa(".3gp", MediaKind::Video),
    fa(".mp3", MediaKind::Audio),
    fa(".flac", MediaKind::Audio),
    fa(".ogg", MediaKind::Audio),
    fa(".oga", MediaKind::Audio),
    fa(".m4a", MediaKind::Audio),
    fa(".wav", MediaKind::Audio),
    fa(".opus", MediaKind::Audio),
    fa(".aac", MediaKind::Audio),
    fa(".wma", MediaKind::Audio),
    fa(".m3u", MediaKind::Playlist),
    fa(".m3u8", MediaKind::Playlist),
    fa(".pls", MediaKind::Playlist),
];

/// Extension normalisée (`.mkv`) d'un chemin Windows ou POSIX,
/// insensible à la casse. `None` sans extension réelle.
pub fn extension_of(path: &str) -> Option<String> {
    let base = path.rsplit(['\\', '/']).next()?;
    let dot = base.rfind('.')?;
    if dot == 0 || dot + 1 >= base.len() {
        return None;
    }
    Some(base[dot..].to_ascii_lowercase())
}

pub fn association_for_path(path: &str) -> Option<FileAssociation> {
    let ext = extension_of(path)?;
    ASSOCIATIONS.iter().find(|a| a.extension == ext).copied()
}

pub fn is_supported_media(path: &str) -> bool {
    association_for_path(path).is_some()
}

/// Chemin d'exécutable acceptable dans une commande Windows :
/// absolu, `.exe`, sans guillemet (sinon la commande citée
/// serait cassable par un chemin piégé).
fn valid_exe_path(exe: &str) -> bool {
    !exe.is_empty()
        && !exe.contains('"')
        && !exe.contains('\0')
        && exe.to_ascii_lowercase().ends_with(".exe")
        && (exe.contains(":\\") || exe.starts_with("\\\\"))
}

/// Commande « ouvrir » enregistrée pour chaque ProgID :
/// `"C:\…\PandiaNeuf.exe" "%1"`. Les guillemets protègent les
/// chemins avec espaces, des deux côtés.
pub fn open_command(exe_path: &str) -> Option<String> {
    if !valid_exe_path(exe_path) {
        return None;
    }
    Some(format!("\"{exe_path}\" \"%1\""))
}

/// Une écriture de registre du plan. Toujours `HKCU` :
/// aucun droit administrateur, aucun autre utilisateur touché.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryEntry {
    pub hive: &'static str,
    pub key: String,
    /// `None` = valeur par défaut de la clé.
    pub value_name: Option<String>,
    pub value: String,
}

fn reg(key: String, value_name: Option<&str>, value: String) -> RegistryEntry {
    RegistryEntry {
        hive: "HKCU",
        key,
        value_name: value_name.map(str::to_string),
        value,
    }
}

/// Plan d'enregistrement minimal toujours posé à
/// l'installation (visibilité Jump List sans forcer
/// les associations) : `HKCU\Software\Classes\
/// Applications\PandiaNeuf.exe` avec `FriendlyAppName`,
/// `DefaultIcon` et `shell\open\command`, SANS
/// `SupportedTypes` ni `NoOpenWith` quand les
/// associations ne sont pas demandées — conditions
/// Microsoft pour que `SHAddToRecentDocs` enregistre
/// automatiquement le type lu pour Pandia, par
/// utilisateur, sans `UserChoice` ni défaut forcé.
/// Avec associations demandées, `SupportedTypes`
/// déclare tous les types proposés. Propriété stricte
/// côté scripts : clé étrangère/partielle = refus
/// avant modification, snapshot/restauration en échec,
/// mise à jour/rollback synchronisent, désinstallation
/// retire seulement si la clé est à nous.
pub fn applications_registration_plan(
    exe_path: &str,
    icon_path: &str,
    with_supported_types: bool,
) -> Option<Vec<RegistryEntry>> {
    let command = open_command(exe_path)?;
    if icon_path.contains('"') || icon_path.contains('\0') {
        return None;
    }
    let app = format!(r"Software\Classes\Applications\{EXE_NAME}");
    let mut out = vec![
        reg(
            app.clone(),
            Some("FriendlyAppName"),
            DISPLAY_NAME.into(),
        ),
        reg(
            format!(r"{app}\DefaultIcon"),
            None,
            format!("\"{icon_path}\",0"),
        ),
        reg(
            format!(r"{app}\shell\open\command"),
            None,
            command,
        ),
    ];
    if with_supported_types {
        for a in ASSOCIATIONS {
            out.push(reg(
                format!(r"{app}\SupportedTypes"),
                Some(a.extension),
                String::new(),
            ));
        }
    }
    Some(out)
}

/// Plan d'enregistrement « Ouvrir avec » + capacités, en
/// données (opt-in `-RegisterAssociations`). Ce qu'il
/// ne contient volontairement pas :
/// `…\Explorer\FileExts\…\UserChoice` (le défaut de
/// l'utilisateur, protégé par Windows) et tout `HKLM`.
/// L'utilisateur choisit Pandia par défaut, ou non, dans
/// Paramètres > Applications par défaut.
pub fn registry_plan(exe_path: &str, icon_path: &str) -> Option<Vec<RegistryEntry>> {
    let command = open_command(exe_path)?;
    if icon_path.contains('"') || icon_path.contains('\0') {
        return None;
    }
    let mut out = Vec::new();
    for kind in [MediaKind::Video, MediaKind::Audio, MediaKind::Playlist] {
        let base = format!(r"Software\Classes\{}", kind.prog_id());
        out.push(reg(base.clone(), None, kind.description_fr().into()));
        out.push(reg(
            format!(r"{base}\DefaultIcon"),
            None,
            format!("\"{icon_path}\",0"),
        ));
        out.push(reg(
            format!(r"{base}\shell\open"),
            Some("FriendlyAppName"),
            DISPLAY_NAME.into(),
        ));
        out.push(reg(
            format!(r"{base}\shell\open\command"),
            None,
            command.clone(),
        ));
    }
    // « Ouvrir avec » par exécutable : même
    // enregistrement Applications que le plan par
    // défaut, plus SupportedTypes (opt-in).
    out.extend(applications_registration_plan(
        exe_path, icon_path, true,
    )?);
    // Capacités : c'est ce qui fait apparaître Pandia dans
    // Paramètres > Applications par défaut, choix à l'humain.
    let caps = format!(r"Software\{APP_NAME}\Capabilities");
    out.push(reg(caps.clone(), Some("ApplicationName"), DISPLAY_NAME.into()));
    out.push(reg(
        caps.clone(),
        Some("ApplicationDescription"),
        "Lecteur multimédia Pandia".into(),
    ));
    for a in ASSOCIATIONS {
        out.push(reg(
            format!(r"{caps}\FileAssociations"),
            Some(a.extension),
            a.kind.prog_id().into(),
        ));
    }
    out.push(reg(
        r"Software\RegisteredApplications".into(),
        Some(APP_NAME),
        caps,
    ));
    Some(out)
}

// ------------------------------------------------------------------
// 2. Plan d'installation Windows sans administrateur
// ------------------------------------------------------------------

/// Dossier d'installation, relatif à `%LOCALAPPDATA%`.
pub const INSTALL_REL_DIR: &str = r"Programs\PandiaNeuf";
/// Données utilisateur (réglages, historique), relatif à
/// `%APPDATA%` — aligné sur `settings::Settings::data_dir`.
/// Conservées à la désinstallation sauf demande explicite.
pub const DATA_REL_DIR: &str = "PandiaNeuf";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutLocation {
    Desktop,
    StartMenu,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub location: ShortcutLocation,
    /// Chemin modèle ; le script résout Bureau/Menu démarrer
    /// réels (redirections OneDrive comprises) via Windows.
    pub path_template: &'static str,
    pub target_file: &'static str,
    pub icon_file: &'static str,
    pub description_fr: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InstallFile {
    /// Nom dans le paquet source.
    pub source_name: &'static str,
    /// Nom installé, dans le dossier PandiaNeuf uniquement.
    pub dest_name: &'static str,
    pub required: bool,
    pub role_fr: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallStep {
    /// Vérifier les sources avant de toucher quoi que ce soit.
    VerifySources,
    /// Préflight COM raccourcis (temporaire unique,
    /// AppUserModelID posé/relu, nettoyé) avant toute
    /// copie quand des raccourcis sont demandés : échec
    /// = refus avant modification.
    PreflightShortcuts,
    CreateInstallDir,
    CopyFiles,
    CreateShortcuts,
    /// Toujours : clé `Applications\PandiaNeuf.exe`
    /// minimale (FriendlyAppName, DefaultIcon,
    /// shell\open\command, sans SupportedTypes ni
    /// NoOpenWith hors opt-in) pour la visibilité Jump
    /// List par enregistrement automatique Microsoft,
    /// sans forcer les associations. Propriété stricte
    /// vérifiée avant toute copie.
    RegisterApplicationsKey,
    /// Uniquement si l'utilisateur le demande (`-RegisterAssociations`).
    RegisterOpenWithOptIn,
    WriteManifest,
    /// Entrée Paramètres > Applications installées (HKCU),
    /// synchronisée à l'installation, à la mise à jour et au
    /// rollback, retirée à la désinstallation.
    RegisterInstalledApp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallPlan {
    pub app_name: &'static str,
    pub display_name: &'static str,
    /// AppUserModelID posé sur les raccourcis installés
    /// (propriété shell `System.AppUserModel.ID`), égal à
    /// celui du processus (`jump_list.rs`) : Jump List,
    /// récents et épinglage se rattachent à Pandia
    /// installé. Mise à jour/rollback reposent
    /// l'identifiant sur les raccourcis existants
    /// appartenant à Pandia (cible vérifiée) sans les
    /// recréer, désinstallation les retire comme avant.
    pub app_user_model_id: &'static str,
    /// Jamais d'élévation : tout vit sous le profil utilisateur.
    pub requires_admin: bool,
    pub install_dir_template: &'static str,
    pub data_dir_template: &'static str,
    pub files: &'static [InstallFile],
    pub shortcuts: [Shortcut; 2],
    pub steps: &'static [InstallStep],
}

const INSTALL_FILES: &[InstallFile] = &[
    InstallFile {
        source_name: "pandia-neuf.exe",
        dest_name: EXE_NAME,
        required: true,
        role_fr: "lecteur",
    },
    InstallFile {
        source_name: LIBMPV_DLL,
        dest_name: LIBMPV_DLL,
        required: true,
        role_fr: "libmpv embarquée, à côté de l'exécutable",
    },
    InstallFile {
        source_name: ICON_FILE,
        dest_name: ICON_FILE,
        required: false,
        role_fr: "icône panda détourée (raccourcis, associations)",
    },
    InstallFile {
        source_name: PANDA_PNG,
        dest_name: PANDA_PNG,
        required: false,
        role_fr: "panda détouré (état vide, écran de mise à jour)",
    },
    InstallFile {
        source_name: "uninstall.ps1",
        dest_name: "uninstall.ps1",
        required: false,
        role_fr: "désinstallation prudente, copiée sur place",
    },
];

const INSTALL_STEPS: &[InstallStep] = &[
    InstallStep::VerifySources,
    InstallStep::PreflightShortcuts,
    InstallStep::CreateInstallDir,
    InstallStep::CopyFiles,
    InstallStep::CreateShortcuts,
    InstallStep::RegisterApplicationsKey,
    InstallStep::RegisterOpenWithOptIn,
    InstallStep::WriteManifest,
    InstallStep::RegisterInstalledApp,
];

pub fn install_plan() -> InstallPlan {
    InstallPlan {
        app_name: APP_NAME,
        display_name: DISPLAY_NAME,
        app_user_model_id: crate::jump_list::APP_USER_MODEL_ID,
        requires_admin: false,
        install_dir_template: r"%LOCALAPPDATA%\Programs\PandiaNeuf",
        data_dir_template: r"%APPDATA%\PandiaNeuf",
        files: INSTALL_FILES,
        shortcuts: [
            Shortcut {
                location: ShortcutLocation::Desktop,
                path_template: r"%USERPROFILE%\Desktop\PandiaNeuf.lnk",
                target_file: EXE_NAME,
                icon_file: ICON_FILE,
                description_fr: "Lecteur multimédia Pandia",
            },
            Shortcut {
                location: ShortcutLocation::StartMenu,
                path_template:
                    r"%APPDATA%\Microsoft\Windows\Start Menu\Programs\PandiaNeuf.lnk",
                target_file: EXE_NAME,
                icon_file: ICON_FILE,
                description_fr: "Lecteur multimédia Pandia",
            },
        ],
        steps: INSTALL_STEPS,
    }
}

/// Entrée « Applications installées » en données pures.
/// `estimated_size_kb` est la taille réelle des fichiers
/// connus installés, mesurée par le script ; aucun éditeur
/// n'est inventé tant que la licence/identité de distribution
/// n'est pas choisie.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstalledAppEntry {
    pub hive: &'static str,
    pub key: &'static str,
    pub display_name: &'static str,
    pub display_version: String,
    pub install_location: String,
    pub display_icon: String,
    pub uninstall_string: String,
    pub quiet_uninstall_string: String,
    pub estimated_size_kb: u32,
    pub no_modify: bool,
    pub no_repair: bool,
}

/// Construit l'entrée seulement pour le dossier exact
/// `…\Programs\PandiaNeuf`, une version semver valide, une
/// taille non nulle et le vrai `powershell.exe` système.
/// Les chemins sont cités : espaces et accents ne cassent
/// pas la commande de désinstallation.
pub fn installed_app_entry(
    install_dir: &str,
    powershell_path: &str,
    icon_path: &str,
    version: &str,
    estimated_size_kb: u32,
) -> Option<InstalledAppEntry> {
    let install_dir = normalize_win_path(install_dir);
    if install_dir.contains('"')
        || install_dir.contains('\0')
        || has_parent_segment(&install_dir)
        || !install_dir
            .to_ascii_lowercase()
            .ends_with(r"\programs\pandianeuf")
        || !(install_dir.contains(":\\") || install_dir.starts_with("\\\\"))
        || !valid_exe_path(powershell_path)
        || !powershell_path
            .to_ascii_lowercase()
            .ends_with(r"\powershell.exe")
        || estimated_size_kb == 0
        || icon_path.contains('"')
        || icon_path.contains('\0')
        || !is_path_inside(icon_path, &install_dir)
        || !(icon_path.to_ascii_lowercase().ends_with(".ico")
            || icon_path.to_ascii_lowercase().ends_with(".exe"))
    {
        return None;
    }
    let version = Version::parse(version)?;
    let uninstall_script = format!(r"{install_dir}\uninstall.ps1");
    let command = format!(
        "\"{powershell_path}\" -NoProfile -ExecutionPolicy Bypass -File \"{uninstall_script}\" -Apply"
    );
    Some(InstalledAppEntry {
        hive: "HKCU",
        key: UNINSTALL_REGISTRY_KEY,
        display_name: APP_NAME,
        display_version: version.to_string(),
        install_location: install_dir.clone(),
        display_icon: format!("\"{}\",0", normalize_win_path(icon_path)),
        quiet_uninstall_string: format!("{command} -Yes"),
        uninstall_string: command,
        estimated_size_kb,
        no_modify: true,
        no_repair: true,
    })
}

/// Normalise un chemin Windows pour comparaison : `/` -> `\`,
/// doublons réduits, `\` final retiré (sauf racine `C:\`).
pub fn normalize_win_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut prev_sep = false;
    for c in path.trim().chars() {
        let c = if c == '/' { '\\' } else { c };
        if c == '\\' {
            if prev_sep {
                continue;
            }
            prev_sep = true;
        } else {
            prev_sep = false;
        }
        out.push(c);
    }
    while out.len() > 3 && out.ends_with('\\') {
        out.pop();
    }
    out
}

fn has_parent_segment(path: &str) -> bool {
    normalize_win_path(path)
        .split('\\')
        .any(|seg| seg == ".." || seg == ".")
}

/// Le seul dossier où installation et suppression ont le
/// droit d'écrire : exactement
/// `<LOCALAPPDATA>\Programs\PandiaNeuf`, rien d'autre.
pub fn is_safe_install_dir(path: &str, local_app_data: &str) -> bool {
    if local_app_data.trim().is_empty() || has_parent_segment(path) {
        return false;
    }
    let expected = normalize_win_path(&format!(
        "{}\\{INSTALL_REL_DIR}",
        normalize_win_path(local_app_data)
    ));
    normalize_win_path(path).eq_ignore_ascii_case(&expected)
}

/// `child` est-il strictement à l'intérieur de `parent` ?
/// Garde-fou de toute suppression : casse insensible, `..`
/// refusé, le parent lui-même n'est pas « dedans ».
pub fn is_path_inside(child: &str, parent: &str) -> bool {
    if has_parent_segment(child) || has_parent_segment(parent) {
        return false;
    }
    let child = normalize_win_path(child).to_ascii_lowercase();
    let parent = normalize_win_path(parent).to_ascii_lowercase();
    child.len() > parent.len()
        && child.starts_with(&parent)
        && child.as_bytes()[parent.len()] == b'\\'
}

/// Chemin d'installation concret depuis `%LOCALAPPDATA%` réel.
pub fn install_dir(local_app_data: &str) -> Option<String> {
    if local_app_data.trim().is_empty() || has_parent_segment(local_app_data) {
        return None;
    }
    Some(format!(
        "{}\\{INSTALL_REL_DIR}",
        normalize_win_path(local_app_data)
    ))
}

/// Une entrée de registre à retirer à la désinstallation :
/// clé entière, ou une seule valeur (`value_name`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryRemoval {
    pub hive: &'static str,
    pub key: String,
    pub value_name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UninstallPlan {
    /// Raccourcis Bureau + Menu démarrer créés par l'installation.
    pub remove_shortcuts: bool,
    pub registry_removals: Vec<RegistryRemoval>,
    /// Les données (`%APPDATA%\PandiaNeuf`) restent, sauf
    /// demande explicite et confirmée séparément.
    pub keep_data_by_default: bool,
    pub data_dir_template: &'static str,
    /// Le dossier d'installation n'est retiré que s'il ne
    /// contient plus que des fichiers connus du manifeste.
    pub remove_install_dir_only_if_known_files: bool,
}

pub fn uninstall_plan() -> UninstallPlan {
    let mut removals = Vec::new();
    for kind in [MediaKind::Video, MediaKind::Audio, MediaKind::Playlist] {
        removals.push(RegistryRemoval {
            hive: "HKCU",
            key: format!(r"Software\Classes\{}", kind.prog_id()),
            value_name: None,
        });
    }
    removals.push(RegistryRemoval {
        hive: "HKCU",
        key: format!(r"Software\Classes\Applications\{EXE_NAME}"),
        value_name: None,
    });
    removals.push(RegistryRemoval {
        hive: "HKCU",
        key: format!(r"Software\{APP_NAME}"),
        value_name: None,
    });
    removals.push(RegistryRemoval {
        hive: "HKCU",
        key: r"Software\RegisteredApplications".into(),
        value_name: Some(APP_NAME.into()),
    });
    // L'entrée Applications installées part toujours, même si
    // l'utilisateur garde les associations « Ouvrir avec ».
    removals.push(RegistryRemoval {
        hive: "HKCU",
        key: UNINSTALL_REGISTRY_KEY.into(),
        value_name: None,
    });
    UninstallPlan {
        remove_shortcuts: true,
        registry_removals: removals,
        keep_data_by_default: true,
        data_dir_template: r"%APPDATA%\PandiaNeuf",
        remove_install_dir_only_if_known_files: true,
    }
}

// ------------------------------------------------------------------
// 3. Mise à jour : semver, canal séparé, protocole en états
// ------------------------------------------------------------------

/// URL du manifeste de mise à jour : volontairement vide.
/// Aucune adresse inventée ; tant qu'elle n'est pas configurée
/// (constante renseignée à la distribution, ou réglage), la
/// vérification est désactivée proprement, sans erreur.
pub const UPDATE_MANIFEST_URL: &str = "";

/// Clé publique Ed25519 du manifeste signé (hexadécimal),
/// volontairement vide : aucune clé de production n'est
/// générée ni conservée tant que la distribution n'a pas
/// choisi son hébergement et sa clé. Renseignée à la
/// distribution, elle prime sur le réglage utilisateur
/// (voir `update_network::NetworkConfig::resolve`).
pub const UPDATE_PUBLIC_KEY_HEX: &str = "";

/// Canal de mise à jour, séparé de l'ancien Pandia comme le
/// reste de l'identité. Stable refuse les préversions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateChannel {
    Stable,
    Beta,
}

impl UpdateChannel {
    /// Nom du manifeste attendu pour ce canal (le fichier,
    /// pas une URL : l'adresse de base reste à configurer).
    pub fn manifest_name(self) -> &'static str {
        match self {
            UpdateChannel::Stable => "pandia-neuf-stable.json",
            UpdateChannel::Beta => "pandia-neuf-beta.json",
        }
    }
    pub fn accepts(self, version: &Version) -> bool {
        match self {
            UpdateChannel::Stable => !version.is_prerelease(),
            UpdateChannel::Beta => true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateConfig {
    pub manifest_url: String,
    pub channel: UpdateChannel,
}

impl Default for UpdateConfig {
    fn default() -> Self {
        Self {
            manifest_url: UPDATE_MANIFEST_URL.into(),
            channel: UpdateChannel::Stable,
        }
    }
}

impl UpdateConfig {
    /// Configurée seulement si une URL HTTPS explicite est
    /// fournie. Vide ou non-HTTPS = mise à jour désactivée.
    pub fn is_configured(&self) -> bool {
        let u = self.manifest_url.trim();
        u.len() > "https://".len()
            && u.to_ascii_lowercase().starts_with("https://")
            && !u.contains(char::is_whitespace)
    }
}

/// Version sémantique : `1.2.3`, préversion `-beta.1`,
/// métadonnées `+build` ignorées pour la comparaison
/// (règle semver). Préfixe `v` toléré, `1.2` vaut `1.2.0`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: Vec<PreId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreId {
    Num(u64),
    Str(String),
}

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim();
        let text = text.strip_prefix(['v', 'V']).unwrap_or(text);
        let (text, _build) = match text.split_once('+') {
            Some((core, build)) => {
                if build.is_empty() {
                    return None;
                }
                (core, build)
            }
            None => (text, ""),
        };
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let parts: Vec<&str> = core.split('.').collect();
        if parts.is_empty() || parts.len() > 3 {
            return None;
        }
        let mut nums = [0u64; 3];
        for (i, p) in parts.iter().enumerate() {
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            nums[i] = p.parse().ok()?;
        }
        let mut prerelease = Vec::new();
        if let Some(pre) = pre {
            if pre.is_empty() {
                return None;
            }
            for id in pre.split('.') {
                if id.is_empty()
                    || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    return None;
                }
                if id.bytes().all(|b| b.is_ascii_digit()) {
                    prerelease.push(PreId::Num(id.parse().ok()?));
                } else {
                    prerelease.push(PreId::Str(id.to_string()));
                }
            }
        }
        Some(Version {
            major: nums[0],
            minor: nums[1],
            patch: nums[2],
            prerelease,
        })
    }

    pub fn is_prerelease(&self) -> bool {
        !self.prerelease.is_empty()
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.prerelease.is_empty() {
            write!(f, "-")?;
            for (i, id) in self.prerelease.iter().enumerate() {
                if i > 0 {
                    write!(f, ".")?;
                }
                match id {
                    PreId::Num(n) => write!(f, "{n}")?,
                    PreId::Str(s) => write!(f, "{s}")?,
                }
            }
        }
        Ok(())
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| cmp_prerelease(&self.prerelease, &other.prerelease))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Règles semver : une préversion précède la version finale,
/// identifiants numériques comparés en nombres et avant les
/// alphabétiques, liste plus courte d'abord à préfixe égal.
fn cmp_prerelease(a: &[PreId], b: &[PreId]) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            for (x, y) in a.iter().zip(b.iter()) {
                let ord = match (x, y) {
                    (PreId::Num(m), PreId::Num(n)) => m.cmp(n),
                    (PreId::Num(_), PreId::Str(_)) => Ordering::Less,
                    (PreId::Str(_), PreId::Num(_)) => Ordering::Greater,
                    (PreId::Str(s), PreId::Str(t)) => s.cmp(t),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            a.len().cmp(&b.len())
        }
    }
}

/// Mise à jour proposable : strictement plus récente et
/// acceptée par le canal. Jamais de retour en arrière
/// silencieux, jamais de préversion en canal stable.
pub fn update_available(
    current: &Version,
    candidate: &Version,
    channel: UpdateChannel,
) -> bool {
    candidate > current && channel.accepts(candidate)
}

/// Dossiers de travail d'une mise à jour, tous à l'intérieur
/// du dossier d'installation (donc supprimables par la même
/// garde que le reste) : téléchargement en zone d'attente,
/// sauvegarde de l'ancienne version jusqu'à relance prouvée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdatePaths {
    pub staging_dir: String,
    pub backup_dir: String,
    pub downloaded_file: String,
}

pub fn update_paths(install_dir: &str, target: &Version) -> UpdatePaths {
    let base = normalize_win_path(install_dir);
    let staging_dir = format!(r"{base}\.update-staging-{target}");
    UpdatePaths {
        downloaded_file: format!(r"{staging_dir}\PandiaNeuf-{target}.zip"),
        backup_dir: format!(r"{base}\.update-backup"),
        staging_dir,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateStage {
    Checking,
    Downloading,
    Closing,
    Replacing,
    Relaunching,
    RollingBack,
}

/// États du protocole, dans l'ordre imposé :
/// vérifier -> télécharger -> fermer -> remplacer -> relancer,
/// avec retour arrière (rollback) si remplacer ou relancer
/// échoue. L'ancienne version reste intacte jusqu'à
/// `Replacing`, et sauvegardée jusqu'à `Done`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateState {
    /// Aucune URL configurée : pas de vérification du tout.
    Disabled,
    Idle,
    Checking,
    UpToDate,
    Available { version: Version },
    Downloading { version: Version, percent: u8 },
    Downloaded { version: Version },
    ClosingApp { version: Version },
    Replacing { version: Version },
    Relaunching { version: Version },
    RollingBack { version: Version },
    /// Nouvelle version relancée : sauvegarde effaçable.
    Done { version: Version },
    /// Rollback terminé : ancienne version restaurée, à relancer.
    RolledBack { version: Version },
    Failed { stage: UpdateStage, message: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateEvent {
    CheckStarted,
    CheckFound {
        current: Version,
        candidate: Version,
        channel: UpdateChannel,
    },
    CheckFailed { message: String },
    UserConfirmed,
    UserDeclined,
    DownloadProgress { percent: u8 },
    DownloadDone,
    DownloadFailed { message: String },
    /// Téléchargement prêt, l'utilisateur accepte la fermeture.
    CloseConfirmed,
    AppClosed,
    CloseFailed { message: String },
    ReplaceDone,
    ReplaceFailed { message: String },
    RelaunchDone,
    RelaunchFailed { message: String },
    RollbackDone,
    RollbackFailed { message: String },
    Reset,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvalidTransition {
    pub from: &'static str,
    pub event: &'static str,
}

fn state_name(s: &UpdateState) -> &'static str {
    match s {
        UpdateState::Disabled => "Disabled",
        UpdateState::Idle => "Idle",
        UpdateState::Checking => "Checking",
        UpdateState::UpToDate => "UpToDate",
        UpdateState::Available { .. } => "Available",
        UpdateState::Downloading { .. } => "Downloading",
        UpdateState::Downloaded { .. } => "Downloaded",
        UpdateState::ClosingApp { .. } => "ClosingApp",
        UpdateState::Replacing { .. } => "Replacing",
        UpdateState::Relaunching { .. } => "Relaunching",
        UpdateState::RollingBack { .. } => "RollingBack",
        UpdateState::Done { .. } => "Done",
        UpdateState::RolledBack { .. } => "RolledBack",
        UpdateState::Failed { .. } => "Failed",
    }
}

fn event_name(e: &UpdateEvent) -> &'static str {
    match e {
        UpdateEvent::CheckStarted => "CheckStarted",
        UpdateEvent::CheckFound { .. } => "CheckFound",
        UpdateEvent::CheckFailed { .. } => "CheckFailed",
        UpdateEvent::UserConfirmed => "UserConfirmed",
        UpdateEvent::UserDeclined => "UserDeclined",
        UpdateEvent::DownloadProgress { .. } => "DownloadProgress",
        UpdateEvent::DownloadDone => "DownloadDone",
        UpdateEvent::DownloadFailed { .. } => "DownloadFailed",
        UpdateEvent::CloseConfirmed => "CloseConfirmed",
        UpdateEvent::AppClosed => "AppClosed",
        UpdateEvent::CloseFailed { .. } => "CloseFailed",
        UpdateEvent::ReplaceDone => "ReplaceDone",
        UpdateEvent::ReplaceFailed { .. } => "ReplaceFailed",
        UpdateEvent::RelaunchDone => "RelaunchDone",
        UpdateEvent::RelaunchFailed { .. } => "RelaunchFailed",
        UpdateEvent::RollbackDone => "RollbackDone",
        UpdateEvent::RollbackFailed { .. } => "RollbackFailed",
        UpdateEvent::Reset => "Reset",
    }
}

/// État de départ selon la configuration : sans URL, on ne
/// prétend pas vérifier quoi que ce soit.
pub fn initial_update_state(config: &UpdateConfig) -> UpdateState {
    if config.is_configured() {
        UpdateState::Idle
    } else {
        UpdateState::Disabled
    }
}

/// Machine à états du protocole. Toute transition hors ordre
/// (remplacer avant de fermer, télécharger avant de vérifier…)
/// est refusée, pas rattrapée en silence.
pub fn update_transition(
    state: UpdateState,
    event: UpdateEvent,
) -> Result<UpdateState, InvalidTransition> {
    let invalid = InvalidTransition {
        from: state_name(&state),
        event: event_name(&event),
    };
    let next = match (state, event) {
        (UpdateState::Idle, UpdateEvent::CheckStarted) => UpdateState::Checking,
        (
            UpdateState::Checking,
            UpdateEvent::CheckFound {
                current,
                candidate,
                channel,
            },
        ) => {
            if update_available(&current, &candidate, channel) {
                UpdateState::Available { version: candidate }
            } else {
                UpdateState::UpToDate
            }
        }
        (UpdateState::Checking, UpdateEvent::CheckFailed { message }) => {
            UpdateState::Failed {
                stage: UpdateStage::Checking,
                message,
            }
        }
        (UpdateState::Available { version }, UpdateEvent::UserConfirmed) => {
            UpdateState::Downloading { version, percent: 0 }
        }
        (UpdateState::Available { .. }, UpdateEvent::UserDeclined) => {
            UpdateState::Idle
        }
        (
            UpdateState::Downloading { version, percent },
            UpdateEvent::DownloadProgress { percent: p },
        ) => {
            let p = p.min(100);
            if p < percent {
                return Err(invalid); // progression jamais en arrière
            }
            UpdateState::Downloading { version, percent: p }
        }
        (UpdateState::Downloading { version, percent }, UpdateEvent::DownloadDone)
            if percent == 100 =>
        {
            UpdateState::Downloaded { version }
        }
        (UpdateState::Downloading { .. }, UpdateEvent::DownloadFailed { message }) => {
            UpdateState::Failed {
                stage: UpdateStage::Downloading,
                message,
            }
        }
        (UpdateState::Downloaded { version }, UpdateEvent::CloseConfirmed) => {
            UpdateState::ClosingApp { version }
        }
        (UpdateState::ClosingApp { version }, UpdateEvent::AppClosed) => {
            UpdateState::Replacing { version }
        }
        (UpdateState::ClosingApp { .. }, UpdateEvent::CloseFailed { message }) => {
            // Rien n'a été remplacé : l'ancienne version tourne encore.
            UpdateState::Failed {
                stage: UpdateStage::Closing,
                message,
            }
        }
        (UpdateState::Replacing { version }, UpdateEvent::ReplaceDone) => {
            UpdateState::Relaunching { version }
        }
        (UpdateState::Replacing { version }, UpdateEvent::ReplaceFailed { .. }) => {
            UpdateState::RollingBack { version }
        }
        (UpdateState::Relaunching { version }, UpdateEvent::RelaunchDone) => {
            UpdateState::Done { version }
        }
        (UpdateState::Relaunching { version }, UpdateEvent::RelaunchFailed { .. }) => {
            UpdateState::RollingBack { version }
        }
        (UpdateState::RollingBack { version }, UpdateEvent::RollbackDone) => {
            UpdateState::RolledBack { version }
        }
        (UpdateState::RollingBack { .. }, UpdateEvent::RollbackFailed { message }) => {
            UpdateState::Failed {
                stage: UpdateStage::RollingBack,
                message,
            }
        }
        (UpdateState::UpToDate, UpdateEvent::Reset)
        | (UpdateState::Done { .. }, UpdateEvent::Reset)
        | (UpdateState::RolledBack { .. }, UpdateEvent::Reset)
        | (UpdateState::Failed { .. }, UpdateEvent::Reset) => UpdateState::Idle,
        _ => return Err(invalid),
    };
    Ok(next)
}

/// Progression globale affichée (0–100) : le téléchargement
/// occupe l'essentiel de la barre, les autres étapes sont des
/// jalons fixes. `None` = pas de barre (rien en cours).
pub fn update_progress_percent(state: &UpdateState) -> Option<u8> {
    match state {
        UpdateState::Disabled
        | UpdateState::Idle
        | UpdateState::UpToDate
        | UpdateState::Available { .. } => None,
        UpdateState::Checking => Some(5),
        UpdateState::Downloading { percent, .. } => {
            Some((u16::from(*percent) * 70 / 100) as u8)
        }
        UpdateState::Downloaded { .. } => Some(70),
        UpdateState::ClosingApp { .. } => Some(75),
        UpdateState::Replacing { .. } => Some(85),
        UpdateState::Relaunching { .. } => Some(95),
        UpdateState::RollingBack { .. } => Some(90),
        UpdateState::Done { .. } | UpdateState::RolledBack { .. } => Some(100),
        UpdateState::Failed { .. } => None,
    }
}

/// Lissage de la barre : avance douce vers la cible, jamais
/// de dépassement, jamais de retour en arrière à l'écran.
pub fn smooth_percent(current: f32, target: f32, dt_ms: u64) -> f32 {
    if !current.is_finite() || !target.is_finite() {
        return 0.0;
    }
    let current = current.clamp(0.0, 100.0);
    let target = target.clamp(0.0, 100.0);
    if target <= current {
        return current;
    }
    let factor = 1.0 - (-(dt_ms as f32) / 120.0).exp();
    (current + (target - current) * factor.clamp(0.0, 1.0)).min(target)
}

/// Écran de progression décrit en données : fond accent monochrome,
/// panda détouré centré, barre blanche + pourcentage, texte
/// court en français. L'appelant le dessine (Slint), ce
/// module ne fait que le décrire.
#[derive(Clone, Debug, PartialEq)]
pub struct UpdateScreen {
    pub width: f32,
    pub height: f32,
    pub background_blue: u32,
    pub panda_asset: &'static str,
    /// Panda détouré, jamais de carré à fond coloré.
    pub panda_cutout: bool,
    pub title_fr: &'static str,
    pub message_fr: String,
    pub bar_percent: Option<u8>,
    pub bar_color: u32,
    pub show_percent: bool,
}

pub fn update_screen(state: &UpdateState) -> UpdateScreen {
    let message_fr = match state {
        UpdateState::Disabled => "Mise à jour non configurée.".into(),
        UpdateState::Idle => "Prêt.".into(),
        UpdateState::Checking => "Vérification des mises à jour…".into(),
        UpdateState::UpToDate => "Pandia est à jour.".into(),
        UpdateState::Available { version } => {
            format!("Version {version} disponible.")
        }
        UpdateState::Downloading { version, percent } => {
            format!("Téléchargement de la version {version}… {percent} %")
        }
        UpdateState::Downloaded { version } => {
            format!("Version {version} prête à installer.")
        }
        UpdateState::ClosingApp { .. } => "Fermeture de Pandia…".into(),
        UpdateState::Replacing { .. } => "Installation de la nouvelle version…".into(),
        UpdateState::Relaunching { .. } => "Réouverture de Pandia…".into(),
        UpdateState::RollingBack { .. } => {
            "Souci rencontré : retour à l'ancienne version…".into()
        }
        UpdateState::Done { version } => format!("Pandia {version} est prêt."),
        UpdateState::RolledBack { .. } => {
            "Ancienne version restaurée, rien n'est perdu.".into()
        }
        UpdateState::Failed { message, .. } => {
            format!("Mise à jour interrompue : {message}")
        }
    };
    let bar_percent = update_progress_percent(state);
    UpdateScreen {
        width: 420.0,
        height: 320.0,
        background_blue: ACCENT,
        panda_asset: PANDA_PNG,
        panda_cutout: true,
        title_fr: "Mise à jour de Pandia",
        message_fr,
        bar_percent,
        bar_color: 0xffffff,
        show_percent: bar_percent.is_some(),
    }
}

// ------------------------------------------------------------------
// 4. Géométries mini / musique / PiP (fonctions pures)
// ------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowMode {
    Normal,
    Mini,
    Music,
    PictureInPicture,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModeSpec {
    pub mode: WindowMode,
    /// Mini, musique et PiP flottent au-dessus des autres
    /// fenêtres ; la fenêtre normale, non.
    pub always_on_top: bool,
    pub resizable: bool,
    pub min_w: f32,
    pub min_h: f32,
}

pub fn mode_spec(mode: WindowMode) -> ModeSpec {
    match mode {
        WindowMode::Normal => ModeSpec {
            mode,
            always_on_top: false,
            resizable: true,
            min_w: 480.0,
            min_h: 320.0,
        },
        WindowMode::Mini => ModeSpec {
            mode,
            always_on_top: true,
            resizable: true,
            min_w: 200.0,
            min_h: 120.0,
        },
        WindowMode::Music => ModeSpec {
            mode,
            always_on_top: true,
            resizable: false,
            min_w: MINI_W,
            min_h: MINI_W,
        },
        WindowMode::PictureInPicture => ModeSpec {
            mode,
            always_on_top: true,
            resizable: true,
            min_w: 240.0,
            min_h: 135.0,
        },
    }
}

/// Rapport largeur/hauteur assaini : invalide -> 16/9,
/// extrême borné (portrait 9/16 et panoramique restent ok).
pub fn sanitize_aspect(aspect: f32) -> f32 {
    if aspect.is_finite() && aspect > 0.0 {
        aspect.clamp(0.25, 4.0)
    } else {
        16.0 / 9.0
    }
}

/// Recadre un rectangle dans la zone de travail (écran sans
/// barre des tâches) : taille réduite si besoin, position
/// ramenée dedans. Zone invalide -> rectangle inchangé borné.
pub fn clamp_rect_to_work_area(rect: Rect, work: Rect) -> Rect {
    if !work.w.is_finite() || !work.h.is_finite() || work.w <= 0.0 || work.h <= 0.0 {
        return Rect {
            x: 0.0,
            y: 0.0,
            w: rect.w.max(0.0),
            h: rect.h.max(0.0),
        };
    }
    let w = rect.w.clamp(0.0, work.w);
    let h = rect.h.clamp(0.0, work.h);
    Rect {
        x: rect.x.clamp(work.x, work.x + work.w - w),
        y: rect.y.clamp(work.y, work.y + work.h - h),
        w,
        h,
    }
}

fn anchored(work: Rect, w: f32, h: f32, corner: Corner, margin: f32) -> Rect {
    let margin = if margin.is_finite() { margin.max(0.0) } else { 16.0 };
    let w = w.min((work.w - 2.0 * margin).max(0.0)).max(0.0);
    let h = h.min((work.h - 2.0 * margin).max(0.0)).max(0.0);
    // Zone minuscule : les marges cèdent, la fenêtre tient dedans.
    let (w, h) = if w <= 0.0 || h <= 0.0 {
        (work.w.max(0.0), work.h.max(0.0))
    } else {
        (w, h)
    };
    let x = match corner {
        Corner::TopLeft | Corner::BottomLeft => work.x + margin,
        Corner::TopRight | Corner::BottomRight => work.x + work.w - margin - w,
    };
    let y = match corner {
        Corner::TopLeft | Corner::TopRight => work.y + margin,
        Corner::BottomLeft | Corner::BottomRight => work.y + work.h - margin - h,
    };
    clamp_rect_to_work_area(Rect { x, y, w, h }, work)
}

/// Mini-lecteur façon IINA : 300 de large, hauteur selon le
/// rapport de la vidéo, ancré en bas à droite, au premier plan
/// (voir `mode_spec`). Les contrôles se superposent à l'image.
pub fn mini_geometry(work: Rect, aspect: f32) -> Rect {
    let aspect = sanitize_aspect(aspect);
    anchored(work, MINI_W, MINI_W / aspect, Corner::BottomRight, 16.0)
}

/// Côté du carré musique adapté à l'écran Windows :
/// référence IINA 300 pt, mais 300 px logiques sont trop
/// petits sur un bureau 1080p (test écran Redouane 8,2/10).
/// On vise 22 % de la largeur utile (422 sur 1920,
/// test écran 22 déc. : encore petit à 384), plafond 440,
/// plancher 300 tant que la zone réelle le
/// permet. Petit écran logique : les marges cèdent d'abord
/// (carré 300 dans une zone de 320), puis le carré rétrécit
/// honnêtement à la plus petite dimension réelle de la
/// zone — jamais un bureau 1920×1080 inventé ni un carré
/// ancré hors écran. Zone invalide seule = repli 300.
/// Source unique de la taille : modèle musique, contraintes
/// et interface la lisent, jamais un second 300 recopié.
pub fn music_size(work: Rect) -> f32 {
    if !work.w.is_finite() || !work.h.is_finite() || work.w <= 0.0 || work.h <= 0.0 {
        return MINI_W;
    }
    let desired = (work.w * 0.22).clamp(MINI_W, 440.0);
    let room_with_margins = (work.w - 32.0).min(work.h - 32.0);
    if room_with_margins >= MINI_W {
        desired.min(room_with_margins).round()
    } else {
        desired.min(work.w.min(work.h)).round().min(work.w.min(work.h)).max(1.0_f32.min(work.w.min(work.h)))
    }
}

/// Mode musique : carré proportionnel à l'écran, bas à
/// droite avec marge 16 quand la place existe, sinon
/// borné entièrement dans la zone réelle (marges réduites
/// puis nulles sur le petit axe), au premier plan.
pub fn music_geometry(work: Rect) -> Rect {
    let size = music_size(work);
    if !work.w.is_finite() || !work.h.is_finite() || work.w <= 0.0 || work.h <= 0.0 {
        return Rect { x: 0.0, y: 0.0, w: size, h: size };
    }
    let work_x = if work.x.is_finite() { work.x } else { 0.0 };
    let work_y = if work.y.is_finite() { work.y } else { 0.0 };
    Rect {
        x: (work_x + work.w - size - 16.0)
            .clamp(work_x, (work_x + work.w - size).max(work_x)),
        y: (work_y + work.h - size - 16.0)
            .clamp(work_y, (work_y + work.h - size).max(work_y)),
        w: size,
        h: size,
    }
}

/// Picture-in-picture : coin choisi, marge 16, largeur ~28 %
/// de la zone de travail bornée [240, 480], hauteur selon le
/// rapport, jamais plus de 60 % de la hauteur disponible,
/// toujours au premier plan (voir `mode_spec`).
pub fn pip_geometry(work: Rect, aspect: f32, corner: Corner) -> Rect {
    let aspect = sanitize_aspect(aspect);
    let mut w = (work.w * 0.28).clamp(240.0, 480.0);
    let mut h = w / aspect;
    let max_h = work.h * 0.6;
    if h > max_h && max_h > 0.0 {
        h = max_h;
        w = h * aspect;
    }
    anchored(work, w, h, corner, 16.0)
}

/// Rectangle centré (état vide, écran de mise à jour).
pub fn centered_rect(work: Rect, w: f32, h: f32) -> Rect {
    let w = w.min(work.w.max(0.0)).max(0.0);
    let h = h.min(work.h.max(0.0)).max(0.0);
    clamp_rect_to_work_area(
        Rect {
            x: work.x + (work.w - w) / 2.0,
            y: work.y + (work.h - h) / 2.0,
            w,
            h,
        },
        work,
    )
}

/// Empreinte FNV-1a 64 du `Cargo.lock`, fins de ligne
/// normalisées CRLF/CR → LF avant calcul : un checkout
/// Windows (`autocrlf`) ne change pas les dépendances, il
/// ne doit ni faire échouer le test de garde des notices
/// ni changer l'empreinte annoncée. Même règle côté
/// générateur (`packaging/generer-notices.py`) et
/// `.gitattributes` (`Cargo.lock text eol=lf`) : les trois
/// voies donnent la même empreinte pour le même verrou.
pub fn empreinte_verrou(verrou: &[u8]) -> String {
    let mut empreinte: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < verrou.len() {
        let octet = if verrou[i] == b'\r' {
            // CRLF ou CR seul : un seul LF compté.
            if verrou.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
            b'\n'
        } else {
            verrou[i]
        };
        empreinte ^= u64::from(octet);
        empreinte = empreinte.wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    format!("{empreinte:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    // --- Instance unique -------------------------------------

    #[test]
    fn instance_unique_decisions() {
        let files = vec![r"D:\Films\a.mkv".to_string()];
        assert_eq!(
            decide_launch(PrimaryProbe::Free, files.clone()),
            LaunchDecision::BecomePrimary { open: files.clone() }
        );
        assert_eq!(
            decide_launch(PrimaryProbe::Abandoned, files.clone()),
            LaunchDecision::BecomePrimary { open: files.clone() }
        );
        assert_eq!(
            decide_launch(PrimaryProbe::Responsive, files.clone()),
            LaunchDecision::ForwardAndExit { open: files }
        );
        assert_eq!(
            decide_launch(PrimaryProbe::Unresponsive, vec![]),
            LaunchDecision::WaitAndRetry
        );
        assert!(SINGLE_INSTANCE_MUTEX.starts_with(r"Local\"));
        assert!(SINGLE_INSTANCE_PIPE.contains("PandiaNeuf"));
    }

    #[test]
    fn protocole_ouverture_aller_retour() {
        let paths = vec![
            r"D:\Mes Films\été 2026.mkv".to_string(),
            r"C:\Musique\a\b.mp3".to_string(),
        ];
        let msg = encode_open_request(&paths).unwrap();
        assert_eq!(decode_open_request(&msg), Some(paths));
        // Vide = retour au premier plan.
        assert_eq!(
            decode_open_request(&encode_open_request(&[]).unwrap()),
            Some(vec![])
        );
        // Rejets : mauvais en-tête, échappement inconnu, vide.
        assert_eq!(decode_open_request("nimporte quoi"), None);
        assert_eq!(decode_open_request("PANDIA-NEUF/1 OPEN\nC:\\x\\q"), None);
        assert_eq!(encode_open_request(&[String::new()]), None);
    }

    #[test]
    fn arguments_ouverts() {
        let args = vec![
            "--mini".to_string(),
            r"D:\a.mkv".to_string(),
            "".to_string(),
            "https://exemple.invalid/v".to_string(),
        ];
        assert_eq!(parse_open_args(&args).len(), 2);
    }

    // --- Associations ----------------------------------------

    #[test]
    fn extensions_proposees() {
        for ext in [".mkv", ".mp4", ".mp3", ".flac", ".webm", ".m3u8"] {
            assert!(
                ASSOCIATIONS.iter().any(|a| a.extension == ext),
                "manque {ext}"
            );
        }
        // Aucun doublon, tout en minuscules avec point.
        let mut seen = std::collections::HashSet::new();
        for a in ASSOCIATIONS {
            assert!(seen.insert(a.extension), "doublon {}", a.extension);
            assert!(a.extension.starts_with('.'));
            assert_eq!(a.extension, a.extension.to_ascii_lowercase());
        }
        assert_eq!(
            association_for_path(r"D:\Films\Film.MKV").unwrap().kind,
            MediaKind::Video
        );
        assert_eq!(
            association_for_path("chanson.Mp3").unwrap().kind,
            MediaKind::Audio
        );
        assert!(!is_supported_media("document.pdf"));
        assert_eq!(extension_of(r"C:\dossier.sans.fichier"), Some(".fichier".into()));
        assert_eq!(extension_of(r"C:\.mkv"), None);
        assert_eq!(extension_of("sans-extension"), None);
    }

    #[test]
    fn commande_ouvrir_citee() {
        let exe = r"C:\Users\x\AppData\Local\Programs\PandiaNeuf\PandiaNeuf.exe";
        assert_eq!(
            open_command(exe).unwrap(),
            format!("\"{exe}\" \"%1\"")
        );
        assert_eq!(open_command("PandiaNeuf.exe"), None); // relatif
        assert_eq!(open_command(r"C:\x\pas-un-exe.dll"), None);
        assert_eq!(open_command("C:\\x\\\"piege\".exe"), None);
    }

    #[test]
    fn registre_jamais_force() {
        let exe = r"C:\Users\x\AppData\Local\Programs\PandiaNeuf\PandiaNeuf.exe";
        let icon = r"C:\Users\x\AppData\Local\Programs\PandiaNeuf\panda.ico";
        let plan = registry_plan(exe, icon).unwrap();
        assert!(!plan.is_empty());
        for e in &plan {
            assert_eq!(e.hive, "HKCU", "jamais HKLM : {}", e.key);
            assert!(
                !e.key.to_ascii_lowercase().contains("userchoice"),
                "jamais UserChoice : {}",
                e.key
            );
            assert!(!e.key.contains("FileExts"));
        }
        // La commande d'ouverture existe pour les 3 ProgID.
        for kind in [MediaKind::Video, MediaKind::Audio, MediaKind::Playlist] {
            let key = format!(r"Software\Classes\{}\shell\open\command", kind.prog_id());
            assert!(plan.iter().any(|e| e.key == key
                && e.value == format!("\"{exe}\" \"%1\"")));
        }
        // Capacités : .mkv -> ProgID vidéo, choix laissé à Windows.
        assert!(plan.iter().any(|e| {
            e.key.ends_with(r"Capabilities\FileAssociations")
                && e.value_name.as_deref() == Some(".mkv")
                && e.value == "PandiaNeuf.Video"
        }));
        assert_eq!(registry_plan("relatif.exe", icon), None);
        // Plan par défaut (sans associations) : clé
        // Applications minimale exacte, ni SupportedTypes
        // ni NoOpenWith — enregistrement automatique
        // Microsoft possible, aucun défaut forcé.
        let minimal =
            applications_registration_plan(exe, icon, false).unwrap();
        assert_eq!(minimal.len(), 3);
        assert!(minimal.iter().all(|e| e.hive == "HKCU"
            && e.key.starts_with(
                r"Software\Classes\Applications\PandiaNeuf.exe"
            )
            && !e.key.contains("SupportedTypes")
            && e.value_name.as_deref() != Some("NoOpenWith")
            && !e.key.to_ascii_lowercase().contains("userchoice")));
        assert!(minimal.iter().any(|e| {
            e.key == r"Software\Classes\Applications\PandiaNeuf.exe"
                && e.value_name.as_deref() == Some("FriendlyAppName")
                && e.value == "Pandia"
        }));
        assert!(minimal.iter().any(|e| {
            e.key.ends_with(r"Applications\PandiaNeuf.exe\DefaultIcon")
                && e.value == format!("\"{icon}\",0")
        }));
        assert!(minimal.iter().any(|e| {
            e.key
                .ends_with(r"Applications\PandiaNeuf.exe\shell\open\command")
                && e.value == format!("\"{exe}\" \"%1\"")
        }));
        // Avec associations : SupportedTypes complet en plus.
        let full =
            applications_registration_plan(exe, icon, true).unwrap();
        assert_eq!(full.len(), 3 + ASSOCIATIONS.len());
        assert!(full.iter().any(|e| {
            e.key.ends_with(r"SupportedTypes")
                && e.value_name.as_deref() == Some(".mkv")
        }));
        assert_eq!(
            applications_registration_plan("relatif.exe", icon, false),
            None
        );
    }

    // --- Installation ----------------------------------------

    #[test]
    fn plan_installation_sans_admin() {
        let plan = install_plan();
        assert!(!plan.requires_admin);
        assert_eq!(plan.install_dir_template, r"%LOCALAPPDATA%\Programs\PandiaNeuf");
        assert_eq!(plan.data_dir_template, r"%APPDATA%\PandiaNeuf");
        // libmpv embarquée obligatoire, à côté de l'exe.
        let dll = plan.files.iter().find(|f| f.dest_name == LIBMPV_DLL).unwrap();
        assert!(dll.required);
        assert!(plan.files.iter().any(|f| f.dest_name == EXE_NAME && f.required));
        assert!(plan.files.iter().any(|f| f.dest_name == ICON_FILE));
        // Raccourcis bureau + menu démarrer, icône panda.
        assert_eq!(plan.shortcuts.len(), 2);
        assert!(plan
            .shortcuts
            .iter()
            .any(|s| s.location == ShortcutLocation::Desktop));
        assert!(plan
            .shortcuts
            .iter()
            .any(|s| s.location == ShortcutLocation::StartMenu));
        assert!(plan.shortcuts.iter().all(|s| s.icon_file == ICON_FILE
            && s.target_file == EXE_NAME
            && s.path_template.ends_with("PandiaNeuf.lnk")));
        // Identité Shell des raccourcis = celle du processus.
        assert_eq!(
            plan.app_user_model_id,
            crate::jump_list::APP_USER_MODEL_ID
        );
        assert!(crate::jump_list::valid_app_user_model_id(
            plan.app_user_model_id
        ));
        // Sources vérifiées avant toute copie, associations en opt-in.
        assert_eq!(plan.steps.first(), Some(&InstallStep::VerifySources));
        assert!(plan.steps.contains(&InstallStep::RegisterApplicationsKey));
        assert!(plan.steps.contains(&InstallStep::RegisterOpenWithOptIn));
    }

    #[test]
    fn garde_dossier_installation() {
        let local = r"C:\Users\x\AppData\Local";
        let dir = install_dir(local).unwrap();
        assert_eq!(dir, r"C:\Users\x\AppData\Local\Programs\PandiaNeuf");
        assert!(is_safe_install_dir(&dir, local));
        assert!(is_safe_install_dir(
            r"c:/users/x/appdata/local/programs/pandianeuf/",
            local
        ));
        // Tout le reste est refusé.
        assert!(!is_safe_install_dir(local, local));
        assert!(!is_safe_install_dir(r"C:\Users\x\AppData\Local\Programs", local));
        assert!(!is_safe_install_dir(
            r"C:\Users\x\AppData\Local\Programs\Pandia",
            local
        ));
        assert!(!is_safe_install_dir(
            r"C:\Users\x\AppData\Local\Programs\PandiaNeuf\..\PandiaNeuf",
            local
        ));
        assert!(!is_safe_install_dir(r"C:\Program Files\PandiaNeuf", local));
        assert_eq!(install_dir(""), None);
    }

    #[test]
    fn suppression_uniquement_dedans() {
        let dir = r"C:\Users\x\AppData\Local\Programs\PandiaNeuf";
        assert!(is_path_inside(&format!(r"{dir}\PandiaNeuf.exe"), dir));
        assert!(is_path_inside(&format!(r"{dir}\.update-backup\libmpv-2.dll"), dir));
        assert!(!is_path_inside(dir, dir));
        assert!(!is_path_inside(r"C:\Users\x\AppData\Local\Programs\Autre\x", dir));
        assert!(!is_path_inside(
            &format!(r"{dir}\..\PandiaNeuf2\x"),
            dir
        ));
        // Préfixe trompeur : PandiaNeuf2 n'est pas dans PandiaNeuf.
        assert!(!is_path_inside(
            r"C:\Users\x\AppData\Local\Programs\PandiaNeuf2\x",
            dir
        ));
    }

    #[test]
    fn plan_desinstallation_prudent() {
        let plan = uninstall_plan();
        assert!(plan.remove_shortcuts);
        assert!(plan.keep_data_by_default);
        assert!(plan.remove_install_dir_only_if_known_files);
        assert!(plan.registry_removals.iter().all(|r| r.hive == "HKCU"));
        assert!(plan
            .registry_removals
            .iter()
            .all(|r| !r.key.to_ascii_lowercase().contains("userchoice")));
    }

    #[test]
    fn entree_applications_installees_hkcu_et_commande_citee() {
        let dir = r"C:\Users\Léa\AppData\Local\Programs\PandiaNeuf";
        let ps = r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe";
        let entry = installed_app_entry(dir, ps, &format!(r"{dir}\panda.ico"), "0.2.0-beta.1", 136_000).unwrap();
        assert_eq!(entry.hive, "HKCU");
        assert_eq!(entry.key, UNINSTALL_REGISTRY_KEY);
        assert_eq!(entry.display_name, "PandiaNeuf");
        assert_eq!(entry.display_version, "0.2.0-beta.1");
        assert_eq!(entry.install_location, dir);
        assert!(entry.display_icon.ends_with("\\panda.ico\",0"));
        assert!(entry.uninstall_string.contains(&format!("\"{ps}\"")));
        assert!(entry
            .uninstall_string
            .contains(&format!("\"{dir}\\uninstall.ps1\" -Apply")));
        assert!(entry.quiet_uninstall_string.ends_with(" -Yes"));
        assert!(entry.no_modify && entry.no_repair);
        assert!(install_plan()
            .steps
            .contains(&InstallStep::RegisterInstalledApp));
        assert!(uninstall_plan()
            .registry_removals
            .iter()
            .any(|r| r.key == UNINSTALL_REGISTRY_KEY && r.value_name.is_none()));
        // Refus : autre dossier, PowerShell inventé, version ou
        // taille invalides, guillemet piégé.
        assert!(installed_app_entry(r"C:\Program Files\PandiaNeuf", ps, r"C:\Program Files\PandiaNeuf\panda.ico", "0.2.0", 1).is_none());
        assert!(installed_app_entry(dir, r"C:\tmp\powershell.exe.evil", &format!(r"{dir}\panda.ico"), "0.2.0", 1).is_none());
        assert!(installed_app_entry(dir, ps, &format!(r"{dir}\panda.ico"), "pas-une-version", 1).is_none());
        assert!(installed_app_entry(dir, ps, &format!(r"{dir}\panda.ico"), "0.2.0", 0).is_none());
        assert!(installed_app_entry(
            "C:\\Users\\x\"\\Programs\\PandiaNeuf",
            ps,
            r"C:\Users\x\AppData\Local\Programs\PandiaNeuf\panda.ico",
            "0.2.0",
            1
        )
        .is_none());
        assert!(installed_app_entry(
            dir,
            ps,
            r"C:\ailleurs\panda.ico",
            "0.2.0",
            1
        )
        .is_none());
    }

    #[test]
    fn extensions_recentes_et_associations_alignees() {
        // Garde cohérence récents/associations : tout type
        // proposé dans « Ouvrir avec »/SupportedTypes
        // (vidéo/audio, .3gp compris) est un média
        // ouvrable qui alimente les récents Shell, et
        // réciproquement ; les listes de lecture sont
        // l'écart voulu (dépliées, jamais un récent
        // média), alignées elles aussi. Les trois scripts
        // déclarent les mêmes extensions que cette source.
        use std::collections::BTreeSet;
        let media_assoc: BTreeSet<&str> = ASSOCIATIONS
            .iter()
            .filter(|a| a.kind != MediaKind::Playlist)
            .map(|a| a.extension.trim_start_matches('.'))
            .collect();
        let media_launch: BTreeSet<&str> =
            crate::launch::MEDIA_EXTENSIONS.iter().copied().collect();
        assert_eq!(media_assoc, media_launch,
            "associations vidéo/audio != MEDIA_EXTENSIONS (récents)");
        let playlist_assoc: BTreeSet<&str> = ASSOCIATIONS
            .iter()
            .filter(|a| a.kind == MediaKind::Playlist)
            .map(|a| a.extension.trim_start_matches('.'))
            .collect();
        let playlist_launch: BTreeSet<&str> =
            crate::launch::PLAYLIST_EXTENSIONS.iter().copied().collect();
        assert_eq!(playlist_assoc, playlist_launch,
            "associations playlist != PLAYLIST_EXTENSIONS");
        for script in [
            include_str!("../packaging/install.ps1"),
            include_str!("../packaging/update.ps1"),
            include_str!("../packaging/uninstall.ps1"),
        ] {
            for assoc in ASSOCIATIONS {
                assert!(
                    script.contains(&format!("'{}'", assoc.extension)),
                    "script sans l'extension {}",
                    assoc.extension
                );
            }
        }
    }

    #[test]
    fn scripts_synchronisent_entree_applications_installees() {
        // Garde distribuable : même clé HKCU dans les trois
        // scripts, version/taille synchronisées à la mise à
        // jour et au rollback, retrait seulement si l'entrée
        // pointe encore vers notre installation.
        let install = include_str!("../packaging/install.ps1");
        let update = include_str!("../packaging/update.ps1");
        let uninstall = include_str!("../packaging/uninstall.ps1");
        for script in [install, update, uninstall] {
            assert!(script.contains(
                r"HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\PandiaNeuf"
            ));
            assert!(!script.contains(
                r"HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall"
            ));
        }
        for attendu in ["DisplayName", "DisplayVersion", "InstallLocation",
                        "DisplayIcon", "UninstallString",
                        "QuietUninstallString", "EstimatedSize",
                        "NoModify", "NoRepair", "InstallDate"] {
            assert!(install.contains(attendu), "install.ps1 sans {attendu}");
            assert!(update.contains(attendu), "update.ps1 sans {attendu}");
        }
        assert!(update.contains("Sync-InstalledAppEntry $InstallDir $newVersion"));
        assert!(update.contains("Sync-InstalledAppEntry $InstallDir $version"));
        assert!(install.contains("Restore-UninstallEntrySnapshot"));
        assert!(update.contains("Restore-UninstallEntrySnapshot"));
        assert!(uninstall.contains("Test-InstalledAppEntryOurs"));
        assert!(uninstall.contains("entree Applications installees"));
        assert!(uninstall.contains("elle ne pointe plus vers notre installation"));
    }

    #[test]
    fn scripts_cle_applications_jump_list_et_proprietes() {
        // Garde Jump List sans associations forcées :
        // clé Applications par défaut sans SupportedTypes
        // ni NoOpenWith, propriété stricte/snapshot dans
        // install+update, sync update/rollback, retrait
        // désinstallation seulement si nôtre, aucun
        // UserChoice écrit nulle part.
        let install = include_str!("../packaging/install.ps1");
        let update = include_str!("../packaging/update.ps1");
        let uninstall = include_str!("../packaging/uninstall.ps1");
        for script in [install, update, uninstall] {
            assert!(script.contains(
                r"HKCU:\Software\Classes\Applications\$ExeName"
            ));
            assert!(
                !script.contains(r"FileExts\"),
                "UserChoice/FileExts écrit par un script"
            );
        }
        for script in [install, update] {
            for needle in [
                "function Assert-ApplicationsKeyOwnership",
                "function Get-RegistryTreeSnapshot",
                "function Restore-RegistryTreeSnapshot",
                "function Write-ApplicationsRegistration",
                "FriendlyAppName",
                "DefaultIcon",
                "NoOpenWith present",
                "SupportedTypes partiel",
                "registre restaure",
                "sans SupportedTypes ni NoOpenWith",
            ] {
                assert!(script.contains(needle), "script sans {needle}");
            }
        }
        // Install : propriété vérifiée et annoncée en
        // dry-run, écriture toujours (associations ou
        // non, SupportedTypes seulement si demandées).
        assert!(install.contains(
            "Assert-ApplicationsKeyOwnership $InstallDir $RegisterAssociations.IsPresent"
        ));
        assert!(install.contains(
            "Write-ApplicationsRegistration $InstallDir $iconPath $RegisterAssociations.IsPresent"
        ));
        let ownership_at = install
            .find("Assert-ApplicationsKeyOwnership $InstallDir")
            .unwrap();
        let copy_at = install
            .find("Copy-Item -LiteralPath $copy.Source")
            .unwrap();
        assert!(ownership_at < copy_at, "propriété avant copies");
        // Raccourcis existants : cible exacte ou refus
        // avant modification ; sonde destinations bornée
        // avant copies ; préflight COM gardé.
        for needle in [
            "function Assert-ExistingShortcutOwnership",
            "jamais ecrase",
            "function Test-DestinationWritable",
            "PandiaNeuf-probe-",
            "Test-DestinationWritable $InstallDir",
            "function Test-ShortcutAppIdPreflight",
        ] {
            assert!(install.contains(needle), "install.ps1 sans {needle}");
        }
        let probe_at = install
            .find("Test-DestinationWritable $InstallDir")
            .unwrap();
        assert!(probe_at < copy_at, "sonde avant copies");
        // Update/rollback : sync sans ajouter de types,
        // propriété refusée avant modification.
        assert!(update.contains(
            "function Sync-ApplicationsRegistration"
        ));
        assert!(update.contains(
            "Write-ApplicationsRegistration $Dir $iconPath $false"
        ));
        assert!(update.contains(
            "Assert-ApplicationsKeyOwnership $InstallDir $false"
        ));
        assert_eq!(
            update.matches("Sync-ApplicationsRegistration $InstallDir")
                .count(),
            2,
            "sync mise à jour + rollback (Restore-Backup)"
        );
        // Désinstallation : retrait seulement si nôtre,
        // revérifié avant suppression.
        assert!(uninstall.contains("function Test-ApplicationsKeyOurs"));
        assert!(uninstall.contains(
            "elle n'est pas exactement la notre"
        ));
        assert!(uninstall.contains(
            "elle a change pendant la confirmation"
        ));
        // Désinstallation, propriété stricte complète :
        // raccourcis à cible exacte seulement (étranger/
        // relatif/illisible/lien conservé et signalé),
        // ProgID/capacités/RegisteredApplications à
        // inventaire exact seulement, plan dry-run qui
        // annonce retraits et conservés, plus aucun
        // contrôle aveugle par sous-chaîne de commande.
        for needle in [
            "function Get-ShortcutVerdict",
            "cible relative rejetee",
            "lien (reparse point)",
            "function Test-ProgIdOurs",
            "function Test-CapabilitiesOurs",
            "function Test-RegisteredApplicationsOurs",
            "Conserve (pas exactement a nous, jamais retire)",
            "change pendant la confirmation",
        ] {
            assert!(uninstall.contains(needle),
                "uninstall.ps1 sans {needle}");
        }
        assert!(
            !uninstall.contains("IndexOf($ExeDest"),
            "uninstall.ps1 : propriété ProgID par sous-chaîne aveugle"
        );
        // Install opt-in : propriété ProgID/capacités/
        // RegisteredApplications refusée avant les copies,
        // snapshot/restauration de chaque arbre touché.
        for needle in [
            "function Assert-AssociationsOwnership",
            "function Write-AssociationsRegistration",
            "Write-AssociationsRegistration $InstallDir $iconPath",
            "Associations echouees, registre restaure",
            "extension inconnue",
        ] {
            assert!(install.contains(needle),
                "install.ps1 sans {needle}");
        }
        let assoc_at = install
            .find("Assert-AssociationsOwnership $InstallDir")
            .unwrap();
        assert!(assoc_at < copy_at,
            "propriété associations avant copies");
        // Message SupportedTypes exact selon l'état relu :
        // absent, vide conservé, complet conservé.
        for script in [install, update] {
            for needle in [
                "SupportedTypes vide preexistant conserve tel quel",
                "SupportedTypes complet preexistant conserve tel quel",
                "aucun SupportedTypes preexistant",
            ] {
                assert!(script.contains(needle),
                    "script sans message exact {needle}");
            }
        }
        // Update : cible relative rejetée explicitement,
        // sonde destination des raccourcis à réparer avant
        // modification (rollback et mise à jour).
        for needle in [
            "function Test-DestinationWritable",
            "function Test-ShortcutRepairDestinations",
            "PandiaNeuf-probe-",
            "cible relative/illisible ou etrangere",
            "IsPathRooted($target)",
        ] {
            assert!(update.contains(needle),
                "update.ps1 sans {needle}");
        }
        assert_eq!(
            update.matches("Test-ShortcutRepairDestinations $InstallDir")
                .count(),
            2,
            "sonde raccourcis : rollback + mise à jour"
        );
        let probe_at = update
            .find("Test-ShortcutRepairDestinations $InstallDir")
            .unwrap();
        let restore_at = update
            .find("$restoredVersion = Restore-Backup")
            .unwrap();
        assert!(probe_at < restore_at, "sonde avant rollback");
        let probe2_at = update
            .rfind("Test-ShortcutRepairDestinations $InstallDir")
            .unwrap();
        let backup_at = update
            .find("New-Item -ItemType Directory -Path $backupDir")
            .unwrap();
        assert!(probe2_at < backup_at,
            "sonde avant sauvegarde/copies de mise à jour");
    }

    // --- Versions et canal -----------------------------------

    #[test]
    fn semver_analyse_et_affichage() {
        assert_eq!(v("1.2.3"), Version { major: 1, minor: 2, patch: 3, prerelease: vec![] });
        assert_eq!(v("v0.8.2").to_string(), "0.8.2");
        assert_eq!(v("1.2").to_string(), "1.2.0");
        assert_eq!(v("1.0.0-beta.1+build42").to_string(), "1.0.0-beta.1");
        for bad in ["", "a.b.c", "1..2", "1.2.3.4", "1.0.0-", "-1.0.0", "1.0.0+"] {
            assert_eq!(Version::parse(bad), None, "devrait rejeter {bad:?}");
        }
    }

    #[test]
    fn semver_ordre() {
        // Chaîne de référence de la spécification semver.
        let chain = [
            "1.0.0-alpha",
            "1.0.0-alpha.1",
            "1.0.0-alpha.beta",
            "1.0.0-beta",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0-rc.1",
            "1.0.0",
        ];
        for pair in chain.windows(2) {
            assert!(v(pair[0]) < v(pair[1]), "{} < {}", pair[0], pair[1]);
        }
        assert!(v("0.8.2") < v("0.9.0"));
        assert!(v("2.0.0") > v("1.99.99"));
        assert_eq!(v("1.0.0+aaa"), v("1.0.0+bbb")); // build ignoré
    }

    #[test]
    fn canal_separe_et_url_vide() {
        // Aucune URL inventée : désactivé par défaut.
        assert_eq!(UPDATE_MANIFEST_URL, "");
        assert_eq!(UPDATE_PUBLIC_KEY_HEX, "");
        assert!(!UpdateConfig::default().is_configured());
        assert_eq!(
            initial_update_state(&UpdateConfig::default()),
            UpdateState::Disabled
        );
        let http = UpdateConfig {
            manifest_url: "http://exemple.invalid/x.json".into(),
            channel: UpdateChannel::Stable,
        };
        assert!(!http.is_configured(), "HTTPS seulement");
        // Stable refuse les préversions, bêta les accepte.
        assert!(!update_available(&v("1.0.0"), &v("1.1.0-beta.1"), UpdateChannel::Stable));
        assert!(update_available(&v("1.0.0"), &v("1.1.0-beta.1"), UpdateChannel::Beta));
        assert!(update_available(&v("1.0.0"), &v("1.0.1"), UpdateChannel::Stable));
        // Jamais de retour en arrière ni d'égalité proposée.
        assert!(!update_available(&v("1.0.0"), &v("1.0.0"), UpdateChannel::Beta));
        assert!(!update_available(&v("1.0.0"), &v("0.9.9"), UpdateChannel::Beta));
        assert_ne!(
            UpdateChannel::Stable.manifest_name(),
            UpdateChannel::Beta.manifest_name()
        );
    }

    // --- Protocole de mise à jour ----------------------------

    fn drive(events: Vec<UpdateEvent>) -> UpdateState {
        let mut state = UpdateState::Idle;
        for e in events {
            state = update_transition(state, e).unwrap();
        }
        state
    }

    #[test]
    fn protocole_complet_verifier_telecharger_fermer_remplacer_relancer() {
        let state = drive(vec![
            UpdateEvent::CheckStarted,
            UpdateEvent::CheckFound {
                current: v("0.8.2"),
                candidate: v("0.9.0"),
                channel: UpdateChannel::Stable,
            },
            UpdateEvent::UserConfirmed,
            UpdateEvent::DownloadProgress { percent: 40 },
            UpdateEvent::DownloadProgress { percent: 100 },
            UpdateEvent::DownloadDone,
            UpdateEvent::CloseConfirmed,
            UpdateEvent::AppClosed,
            UpdateEvent::ReplaceDone,
            UpdateEvent::RelaunchDone,
        ]);
        assert_eq!(state, UpdateState::Done { version: v("0.9.0") });
        assert_eq!(update_progress_percent(&state), Some(100));
    }

    #[test]
    fn protocole_a_jour_et_refus() {
        assert_eq!(
            drive(vec![
                UpdateEvent::CheckStarted,
                UpdateEvent::CheckFound {
                    current: v("0.9.0"),
                    candidate: v("0.9.0"),
                    channel: UpdateChannel::Stable,
                },
            ]),
            UpdateState::UpToDate
        );
        assert_eq!(
            drive(vec![
                UpdateEvent::CheckStarted,
                UpdateEvent::CheckFound {
                    current: v("0.8.2"),
                    candidate: v("0.9.0"),
                    channel: UpdateChannel::Stable,
                },
                UpdateEvent::UserDeclined,
            ]),
            UpdateState::Idle
        );
    }

    #[test]
    fn protocole_rollback() {
        // Échec au remplacement -> rollback -> ancienne restaurée.
        let base = vec![
            UpdateEvent::CheckStarted,
            UpdateEvent::CheckFound {
                current: v("0.8.2"),
                candidate: v("0.9.0"),
                channel: UpdateChannel::Stable,
            },
            UpdateEvent::UserConfirmed,
            UpdateEvent::DownloadProgress { percent: 100 },
            UpdateEvent::DownloadDone,
            UpdateEvent::CloseConfirmed,
            UpdateEvent::AppClosed,
        ];
        let mut ev = base.clone();
        ev.push(UpdateEvent::ReplaceFailed { message: "fichier verrouillé".into() });
        ev.push(UpdateEvent::RollbackDone);
        assert_eq!(
            drive(ev),
            UpdateState::RolledBack { version: v("0.9.0") }
        );
        // Échec à la relance -> même rollback.
        let mut ev = base;
        ev.push(UpdateEvent::ReplaceDone);
        ev.push(UpdateEvent::RelaunchFailed { message: "crash".into() });
        assert_eq!(
            drive(ev),
            UpdateState::RollingBack { version: v("0.9.0") }
        );
    }

    #[test]
    fn protocole_transitions_interdites() {
        // Remplacer sans fermer, télécharger sans vérifier,
        // fermer avant la fin du téléchargement : refusés.
        assert!(update_transition(UpdateState::Idle, UpdateEvent::UserConfirmed).is_err());
        assert!(update_transition(
            UpdateState::Downloaded { version: v("0.9.0") },
            UpdateEvent::ReplaceDone
        )
        .is_err());
        assert!(update_transition(
            UpdateState::Downloading { version: v("0.9.0"), percent: 50 },
            UpdateEvent::DownloadDone
        )
        .is_err());
        assert!(update_transition(
            UpdateState::Downloading { version: v("0.9.0"), percent: 50 },
            UpdateEvent::DownloadProgress { percent: 10 }
        )
        .is_err());
        assert!(update_transition(UpdateState::Disabled, UpdateEvent::CheckStarted).is_err());
        // Échec de fermeture : rien remplacé, état Failed propre.
        let s = update_transition(
            UpdateState::ClosingApp { version: v("0.9.0") },
            UpdateEvent::CloseFailed { message: "refus".into() },
        )
        .unwrap();
        assert!(matches!(s, UpdateState::Failed { stage: UpdateStage::Closing, .. }));
    }

    #[test]
    fn chemins_mise_a_jour_dans_le_dossier() {
        let dir = r"C:\Users\x\AppData\Local\Programs\PandiaNeuf";
        let paths = update_paths(dir, &v("0.9.0"));
        assert!(is_path_inside(&paths.staging_dir, dir));
        assert!(is_path_inside(&paths.backup_dir, dir));
        assert!(is_path_inside(&paths.downloaded_file, dir));
    }

    #[test]
    fn ecran_progression_panda_monochrome() {
        let s = update_screen(&UpdateState::Downloading {
            version: v("0.9.0"),
            percent: 50,
        });
        assert_eq!(s.background_blue, 0xf2f2f2);
        assert_eq!(s.panda_asset, PANDA_PNG);
        assert!(s.panda_cutout);
        assert_eq!(s.bar_percent, Some(35)); // 50 % du téléchargement = 35 global
        assert!(s.show_percent);
        assert!(s.message_fr.contains("50 %"));
        let done = update_screen(&UpdateState::Done { version: v("0.9.0") });
        assert_eq!(done.bar_percent, Some(100));
        let idle = update_screen(&UpdateState::Idle);
        assert_eq!(idle.bar_percent, None);
    }

    #[test]
    fn barre_lissee_sans_retour() {
        let mut p = 0.0f32;
        for _ in 0..200 {
            let next = smooth_percent(p, 70.0, 16);
            assert!(next >= p && next <= 70.0);
            p = next;
        }
        assert!((p - 70.0).abs() < 0.5);
        assert_eq!(smooth_percent(50.0, 30.0, 16), 50.0); // jamais en arrière
        assert_eq!(smooth_percent(f32::NAN, 50.0, 16), 0.0);
    }

    // --- Géométries ------------------------------------------

    const WORK: Rect = Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1040.0 };

    #[test]
    fn mini_300_bas_droite() {
        let r = mini_geometry(WORK, 16.0 / 9.0);
        assert_eq!(r.w, 300.0);
        assert!((r.h - 168.75).abs() < 0.01);
        assert_eq!(r.x, 1920.0 - 16.0 - 300.0);
        assert!((r.y - (1040.0 - 16.0 - 168.75)).abs() < 0.01);
        // Rapport invalide -> 16/9, portrait respecté.
        assert_eq!(mini_geometry(WORK, f32::NAN), r);
        assert!(mini_geometry(WORK, 9.0 / 16.0).h > r.h);
    }

    #[test]
    fn musique_carree_proportionnelle_ecran() {
        // 1920 de large : 22 % = 422, plus lisible que les
        // 300 pt IINA transposés tels quels en px Windows.
        let r = music_geometry(WORK);
        assert_eq!((r.w, r.h), (422.0, 422.0));
        assert_eq!(r.x, 1920.0 - 16.0 - 422.0);
        assert_eq!(r.y, 1040.0 - 16.0 - 422.0);
        // Petit écran 1366 : 22 % = 301, proche du
        // plancher IINA 300.
        let small = Rect { x: 0.0, y: 0.0, w: 1366.0, h: 728.0 };
        assert_eq!(music_size(small), 301.0);
        // Très grand écran : plafond 440, jamais envahissant.
        let huge = Rect { x: 0.0, y: 0.0, w: 3840.0, h: 2080.0 };
        assert_eq!(music_size(huge), 440.0);
        // Zone basse : le carré tient toujours dedans.
        let low = Rect { x: 0.0, y: 0.0, w: 1920.0, h: 360.0 };
        assert_eq!(music_size(low), 328.0);
        assert_eq!(music_size(Rect { x: 0.0, y: 0.0, w: f32::NAN, h: 1040.0 }), 300.0);
        // Petits écrans logiques : plancher 300 gardé en
        // réduisant les marges, puis carré borné à la zone
        // réelle, jamais ancré dans un bureau inventé.
        let tight = Rect { x: 40.0, y: 20.0, w: 320.0, h: 320.0 };
        assert_eq!(music_size(tight), 300.0);
        assert_eq!(music_geometry(tight), Rect { x: 44.0, y: 24.0, w: 300.0, h: 300.0 });
        let small = Rect { x: 100.0, y: 50.0, w: 280.0, h: 600.0 };
        assert_eq!(music_size(small), 280.0);
        assert_eq!(music_geometry(small), Rect { x: 100.0, y: 354.0, w: 280.0, h: 280.0 });
        // Dimension fractionnaire (échelle DPI) : jamais
        // arrondie au-dessus de la zone réelle.
        let frac = Rect { x: 0.0, y: 0.0, w: 280.6, h: 600.0 };
        assert!(music_size(frac) <= 280.6);
        assert!(music_geometry(frac).x + music_geometry(frac).w <= 280.6);
        let low_small = Rect { x: -200.0, y: 30.0, w: 1920.0, h: 260.0 };
        assert_eq!(music_size(low_small), 260.0);
        let r = music_geometry(low_small);
        assert!(r.x >= low_small.x && r.y >= low_small.y);
        assert!(r.x + r.w <= low_small.x + low_small.w);
        assert!(r.y + r.h <= low_small.y + low_small.h);
    }

    #[test]
    fn pip_coins_et_bornes() {
        let br = pip_geometry(WORK, 16.0 / 9.0, Corner::BottomRight);
        assert_eq!(br.w, 480.0); // 28 % de 1920 borné à 480
        assert!((br.h - 270.0).abs() < 0.01);
        assert_eq!(br.x, 1920.0 - 16.0 - 480.0);
        assert_eq!(br.y, 1040.0 - 16.0 - 270.0);
        let tl = pip_geometry(WORK, 16.0 / 9.0, Corner::TopLeft);
        assert_eq!((tl.x, tl.y), (16.0, 16.0));
        // Petit écran : tient dedans, marges comprises.
        let small = Rect { x: 0.0, y: 0.0, w: 800.0, h: 600.0 };
        let r = pip_geometry(small, 16.0 / 9.0, Corner::BottomRight);
        assert!(r.x >= 0.0 && r.y >= 0.0);
        assert!(r.x + r.w <= 800.0 && r.y + r.h <= 600.0);
        // Vidéo portrait : hauteur bornée à 60 % de la zone.
        let portrait = pip_geometry(WORK, 9.0 / 16.0, Corner::BottomRight);
        assert!(portrait.h <= 1040.0 * 0.6 + 0.01);
    }

    #[test]
    fn toujours_au_premier_plan() {
        assert!(mode_spec(WindowMode::PictureInPicture).always_on_top);
        assert!(mode_spec(WindowMode::Mini).always_on_top);
        assert!(mode_spec(WindowMode::Music).always_on_top);
        assert!(!mode_spec(WindowMode::Normal).always_on_top);
    }

    #[test]
    fn recadrage_zone_travail() {
        // Zone décalée (barre des tâches, second écran).
        let work = Rect { x: 1920.0, y: 40.0, w: 1280.0, h: 680.0 };
        let r = mini_geometry(work, 16.0 / 9.0);
        assert!(r.x >= work.x && r.y >= work.y);
        assert!(r.x + r.w <= work.x + work.w);
        assert!(r.y + r.h <= work.y + work.h);
        let c = centered_rect(WORK, 420.0, 320.0);
        assert_eq!((c.x, c.y), (750.0, 360.0));
        // Fenêtre plus grande que la zone : réduite dedans.
        let big = clamp_rect_to_work_area(
            Rect { x: -100.0, y: -100.0, w: 5000.0, h: 5000.0 },
            WORK,
        );
        assert_eq!(big, WORK);
    }

    fn decode_base64_test(input: &str) -> Vec<u8> {
        fn v(b: u8) -> u32 {
            match b {
                b'A'..=b'Z' => u32::from(b - b'A'),
                b'a'..=b'z' => u32::from(b - b'a') + 26,
                b'0'..=b'9' => u32::from(b - b'0') + 52,
                b'+' => 62,
                b'/' => 63,
                _ => panic!("base64 invalide"),
            }
        }
        let b = input.as_bytes();
        assert_eq!(b.len() % 4, 0);
        let mut out = Vec::new();
        for c in b.chunks(4) {
            let pad = c.iter().filter(|&&x| x == b'=').count();
            let n = (v(c[0]) << 18)
                | (v(c[1]) << 12)
                | (if pad > 1 { 0 } else { v(c[2]) } << 6)
                | if pad > 0 { 0 } else { v(c[3]) };
            out.push((n >> 16) as u8);
            if pad < 2 { out.push((n >> 8) as u8); }
            if pad < 1 { out.push(n as u8); }
        }
        out
    }

    #[test]
    fn icone_panda_du_paquet_valide_multi_tailles() {
        // Garde distribuable : panda.ico.b64.txt versionné dans
        // packaging/ (le push snapshot GitHub n'accepte que l'UTF-8),
        // généré depuis rust/assets/panda_transparent.png (détouré,
        // coins transparents) ; build.rs et install.ps1 le décodent.
        let encoded = include_str!("../packaging/panda.ico.b64.txt");
        let payload: String = encoded
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        let ico = decode_base64_test(&payload);
        let ico: &[u8] = &ico;
        let u16le = |o: usize| u16::from_le_bytes([ico[o], ico[o + 1]]);
        let u32le = |o: usize| {
            u32::from_le_bytes([ico[o], ico[o + 1], ico[o + 2], ico[o + 3]])
        };
        assert_eq!(u16le(0), 0, "réservé ICO");
        assert_eq!(u16le(2), 1, "type icône");
        let count = u16le(4) as usize;
        let mut sizes = Vec::new();
        for i in 0..count {
            let e = 6 + i * 16;
            let w = if ico[e] == 0 { 256 } else { ico[e] as u32 };
            let h = if ico[e + 1] == 0 { 256 } else { ico[e + 1] as u32 };
            assert_eq!(w, h, "icône carrée");
            assert_eq!(u16le(e + 6), 32, "32 bits par pixel");
            let (len, off) = (u32le(e + 8) as usize, u32le(e + 12) as usize);
            assert!(off + len <= ico.len(), "entrée dans le fichier");
            assert_eq!(
                &ico[off..off + 8],
                b"\x89PNG\r\n\x1a\n",
                "entrée PNG (transparence conservée)"
            );
            sizes.push(w);
        }
        for attendu in [16, 24, 32, 48, 64, 128, 256] {
            assert!(sizes.contains(&attendu), "taille {attendu} manquante");
        }
        assert_eq!(ICON_FILE, "panda.ico");
    }
    #[test]
    fn licences_du_paquet_honnetes_et_installees() {
        // Garde distribuable : LICENCES.txt versionné, inventaire
        // honnête (licence Pandia non choisie dite, provenance DLL
        // bloquante dite), copié par install.ps1 et retiré par
        // uninstall.ps1 (liste blanche).
        let licences = include_str!("../packaging/LICENCES.txt");
        for attendu in ["Slint", "GPL-3.0", "libmpv", "FFmpeg",
                        "Aucune licence", "POINT BLOQUANT"] {
            assert!(licences.contains(attendu), "LICENCES.txt sans {attendu}");
        }
        let install = include_str!("../packaging/install.ps1");
        assert!(install.contains("LICENCES.txt"), "install.ps1 copie les licences");
        let uninstall = include_str!("../packaging/uninstall.ps1");
        assert!(uninstall.contains("'LICENCES.txt'"),
                "uninstall.ps1 retire les licences (liste blanche)");
        // Journaux miroirs a cote de l'executable installe :
        // connus de la desinstallation, sinon dossier laisse
        // en place et code partiel (preuve isolee 21 dec.).
        for journal in ["'pandia-startup.log'",
                        "'pandia-neuf-crash.log'"] {
            assert!(uninstall.contains(journal),
                    "uninstall.ps1 retire {journal} (liste blanche)");
        }
        // Notices tierces completes : inventaire du graphe
        // Windows reel, AccessKit (aucun fichier de licence
        // livre dans ses crates) couvert par les textes
        // canoniques joints, compte annonce = lignes listees.
        let notices = include_str!("../packaging/NOTICES-TIERS.txt");
        for attendu in ["accesskit 0.25.2", "accesskit_winit 0.34.3",
                        "slint 1.19.1", "libloading 0.8.9",
                        "rfd 0.15.4",
                        "Permission is hereby granted, free of charge",
                        "Apache License",
                        "GNU GENERAL PUBLIC LICENSE",
                        "Crates sans fichier de licence livré"] {
            assert!(notices.contains(attendu),
                    "NOTICES-TIERS.txt sans {attendu}");
        }
        assert!(!notices.contains("TEXTE INTROUVABLE"),
                "aucun composant sans texte de licence joint");
        let annonce: usize = notices
            .lines()
            .find_map(|l| l.strip_prefix(
                "Composants tiers du graphe Windows : "))
            .and_then(|n| n.trim().parse().ok())
            .expect("compte de composants annonce");
        let inventaire = notices
            .split("Crates sans fichier de licence livré")
            .next()
            .expect("inventaire avant section sans fichier");
        let listes = inventaire
            .lines()
            .filter(|l| l.starts_with("- ") && l.contains(" \u{2014} "))
            .count();
        assert_eq!(listes, annonce,
                   "inventaire notices coherent avec le compte");
        let entrees: Vec<&str> = inventaire
            .lines()
            .filter(|l| l.starts_with("- ") && l.contains(" \u{2014} "))
            .collect();
        let mut triees = entrees.clone();
        triees.sort_unstable();
        triees.dedup();
        assert_eq!(triees.len(), entrees.len(),
                   "aucun composant en double dans les notices");
        let cles: Vec<String> = entrees
            .iter()
            .map(|l| l[2..].split(" \u{2014} ").next()
                .unwrap_or_default().to_lowercase())
            .collect();
        let mut cles_triees = cles.clone();
        cles_triees.sort();
        assert_eq!(cles, cles_triees,
                   "inventaire notices trie, aucune substitution");
        assert!(annonce >= 200, "graphe Windows complet, pas un extrait");
        // Derive impossible en silence : l'empreinte FNV-1a du
        // Cargo.lock ecrite par le generateur doit correspondre
        // au verrou actuel, sinon regenerer les notices.
        let empreinte_annoncee = notices
            .lines()
            .find_map(|l| l.strip_prefix(
                "Empreinte Cargo.lock (FNV-1a 64) : "))
            .expect("empreinte Cargo.lock annoncee")
            .trim();
        assert_eq!(empreinte_verrou(include_bytes!("../Cargo.lock")),
                   empreinte_annoncee,
                   "dependances changees : regenerer NOTICES-TIERS.txt");
        for (script, contenu) in [
            ("install.ps1", install),
            ("uninstall.ps1", uninstall),
            ("package.ps1", include_str!("../packaging/package.ps1")),
            ("update.ps1", include_str!("../packaging/update.ps1")),
        ] {
            assert!(contenu.contains("NOTICES-TIERS.txt"),
                    "{script} connait NOTICES-TIERS.txt (liste blanche)");
        }
        assert!(licences.contains("NOTICES-TIERS.txt"),
                "LICENCES.txt renvoie aux notices jointes");
        // Métadonnées exe : VERSIONINFO généré depuis la version
        // réelle du Cargo dans build.rs, jamais recopiée.
        let build = include_str!("../build.rs");
        assert!(build.contains("VERSIONINFO"), "VERSIONINFO Windows");
        assert!(build.contains("CARGO_PKG_VERSION"), "version source unique");
        assert!(build.contains("ProductName"), "nom produit Pandia");
    }
    #[test]
    fn empreinte_verrou_insensible_aux_fins_de_ligne() {
        // Régression 19 déc. 2026 chez Redouane : le même
        // Cargo.lock en CRLF (checkout Windows) donnait une
        // autre empreinte brute et faisait échouer le test
        // des notices alors que rien n'avait dérivé.
        let lf = b"[[package]]\nname = \"x\"\n";
        let crlf = b"[[package]]\r\nname = \"x\"\r\n";
        let cr = b"[[package]]\rname = \"x\"\r";
        assert_eq!(empreinte_verrou(lf), empreinte_verrou(crlf));
        assert_eq!(empreinte_verrou(lf), empreinte_verrou(cr));
        // Un vrai changement de contenu change toujours
        // l'empreinte : la normalisation ne masque rien.
        assert_ne!(empreinte_verrou(lf),
                   empreinte_verrou(b"[[package]]\nname = \"y\"\n"));
        // Le verrou réel converti en CRLF garde l'empreinte
        // annoncée dans les notices.
        // Partir du contenu normalisé : chez Redouane le
        // fichier peut encore être en CRLF après le pull
        // (le nouvel eol=lf ne réécrit pas tout seul un
        // fichier inchangé), convertir aveuglément
        // donnerait CRCRLF.
        let verrou = include_bytes!("../Cargo.lock");
        let mut crlf_reel = Vec::with_capacity(verrou.len() * 2);
        for octet in verrou.iter().filter(|o| **o != b'\r') {
            if *octet == b'\n' {
                crlf_reel.push(b'\r');
            }
            crlf_reel.push(*octet);
        }
        assert_eq!(empreinte_verrou(&crlf_reel),
                   empreinte_verrou(verrou));
    }
    #[test]
    fn paquet_distribuable_liste_blanche_et_empreintes() {
        // Garde distribuable : package.ps1 assemble le paquet en
        // liste blanche fermée, dry-run par défaut, jamais
        // d'écrasement ni de suppression, empreintes SHA-256.
        let package = include_str!("../packaging/package.ps1");
        for attendu in ["PandiaNeuf.exe", "libmpv-2.dll", "install.ps1",
                        "uninstall.ps1", "update.ps1", "LICENCES.txt",
                        "panda.ico.b64.txt", "SHA256SUMS.txt", "NOTES-VERSION.txt",
                        "VERSION.txt", "Get-FileHash", "Dry-run"] {
            assert!(package.contains(attendu), "package.ps1 sans {attendu}");
        }
        assert!(!package.contains("Remove-Item"),
                "package.ps1 ne supprime jamais");
        assert!(package.contains("refus d'ecraser"),
                "package.ps1 refuse d'écraser");
        // Paquet portable pret a extraire : marqueur exact de
        // settings.rs, empreinte incluse, dossier suffixe.
        for attendu in ["[switch]$Portable", "'Pandia portable'",
                        "'portable.txt'", "-portable"] {
            assert!(package.contains(attendu),
                    "package.ps1 portable sans {attendu}");
        }
        // Le marqueur d'un paquet portable est verifie par
        // install/update (liste blanche) mais jamais copie
        // dans une installation classique.
        let install = include_str!("../packaging/install.ps1");
        let update = include_str!("../packaging/update.ps1");
        assert!(install.contains("'portable.txt'"),
                "install verifie le marqueur portable");
        assert!(update.contains("'portable.txt'"),
                "update verifie le marqueur portable");
        assert!(!install.contains("Dest = 'portable.txt'"),
                "install ne copie jamais le marqueur portable");
        assert!(install.contains("portable.txt invalide"),
                "install valide le contenu du marqueur");
        assert!(update.contains("portable.txt invalide"),
                "update valide le contenu du marqueur");
        // Notes de version : produites et empreintées par
        // package.ps1, autorisées et exigées dans les
        // sommes si présentes par install/update, jamais
        // copiées dans l'installation.
        for (script, contenu) in [("install.ps1", install), ("update.ps1", update)] {
            assert!(contenu.contains("NOTES-VERSION.txt"),
                    "{script} connait NOTES-VERSION.txt");
            assert!(contenu.contains("NOTES-VERSION.txt present dans le paquet mais absent de SHA256SUMS.txt")
                    || contenu.contains("'NOTES-VERSION.txt'"),
                    "{script} exige les notes dans les sommes si presentes");
        }
        assert!(!install.contains("Dest = 'NOTES-VERSION.txt'"),
                "install ne copie jamais les notes du paquet");
        let copy_names = update.split("$CopyNames").nth(1).unwrap()
            .split(')').next().unwrap();
        assert!(!copy_names.contains("portable.txt"),
                "update ne copie jamais le marqueur portable");
        // Version de vérité unique + icône valide dès
        // l'assemblage (défauts corrigés le 19 déc. 2026).
        for attendu in ["Assert-ExeVersionMatches",
                        "version embarquee",
                        "ne decode pas en ICO valide"] {
            assert!(package.contains(attendu),
                    "package.ps1 sans {attendu}");
        }
    }
    #[test]
    fn installateur_unique_setup_verifie() {
        // Garde lancement : fichier unique Pandia-Setup genere
        // par package.ps1 -Setup (souche Rust legere setup/ sans
        // dependance + charge utile annexee verifiee par
        // empreinte avant extraction), choix explicites jamais
        // forces, PowerShell systeme cache, aucun processus tue,
        // refus downgrade/corruption. Format partage entre
        // package.ps1 et setup/src/lib.rs : magie identique des
        // deux cotes, version de la souche synchronisee avec
        // l'application.
        let package = include_str!("../packaging/package.ps1");
        for attendu in ["[switch]$Setup", "Pandia-Setup-", "PANDIA-SETUP-V1",
                        "Setup et Portable sont incompatibles",
                        "portant deja une charge utile",
                        "refus d'ecraser : $SetupPath",
                        "SHA256 du Setup"] {
            assert!(package.contains(attendu), "package.ps1 sans {attendu}");
        }
        let lib = include_str!("../setup/src/lib.rs");
        for attendu in ["PANDIA-SETUP-V1", "PAYLOAD_FILES",
                        "RefuseDowngrade", "liste blanche", "panda-setup.ico",
                        "associations: false"] {
            assert!(lib.contains(attendu), "setup/src/lib.rs sans {attendu}");
        }
        let main = include_str!("../setup/src/main.rs");
        for attendu in ["ExecutionPolicy", "CREATE_NO_WINDOW",
                        "windows_subsystem", "SETUP_ICON_NAME",
                        "Aucun processus n'est arrêté"] {
            assert!(main.contains(attendu), "setup/src/main.rs sans {attendu}");
        }
        // Aucune dependance dans la souche : legerete reelle.
        let cargo = include_str!("../setup/Cargo.toml");
        assert!(!cargo.contains("[dependencies]"),
                "souche Setup sans dependance");
        // Version synchronisee souche/application.
        let version = env!("CARGO_PKG_VERSION");
        assert!(cargo.contains(&format!("version = \"{version}\"")),
                "version setup/Cargo.toml synchronisee avec l'application");
        // Le README packaging documente le fichier unique.
        let readme = include_str!("../packaging/README.md");
        for attendu in ["Pandia-Setup", "-Setup", "double-clic"] {
            assert!(readme.contains(attendu), "README packaging sans {attendu}");
        }
    }
    #[test]
    fn installation_verifie_integrite_du_paquet() {
        // Garde distribuable : install.ps1 vérifie SHA256SUMS.txt
        // avant toute modification (dry-run compris), refuse une
        // empreinte différente, un fichier listé absent, un nom
        // hors liste blanche et un doublon ; honnête sur la limite
        // (intégrité contre corruption, pas une signature).
        let install = include_str!("../packaging/install.ps1");
        for attendu in ["SHA256SUMS.txt", "Get-FileHash",
                        "Integrite refusee", "Paquet incomplet",
                        "hors liste blanche", "doublon refuse",
                        "pas une signature"] {
            assert!(install.contains(attendu),
                    "install.ps1 sans {attendu}");
        }
        for attendu in ["Assert-ExeVersionMatches",
                        "ne decode pas en ICO valide. Rien modifie"] {
            assert!(install.contains(attendu),
                    "install.ps1 sans {attendu}");
        }
        // Icône validée avant les copies, jamais après
        // écrasement des binaires.
        let icone = install.find("ne decode pas en ICO valide").unwrap();
        let copies = install.find("Copie : $dest").unwrap();
        assert!(icone < copies, "icône validée avant copies");
        // La vérification précède le plan et l'application.
        let verif = install.find("Integrite refusee").unwrap();
        let plan = install.find("Plan affiche").unwrap();
        assert!(verif < plan, "vérification avant le plan");
    }
    #[test]
    fn mise_a_jour_locale_sauvegarde_et_rollback() {
        // Garde distribuable : update.ps1 applique un paquet local
        // vérifié SHA256, version strictement supérieure, sauvegarde
        // jamais écrasée, staging revérifié, rollback automatique
        // sur échec et rollback manuel ; aucun réseau, aucune URL.
        let update = include_str!("../packaging/update.ps1");
        for attendu in ["SHA256SUMS.txt", "Get-FileHash",
                        ".update-backup-", ".update-staging-",
                        "Rollback automatique", "-Rollback",
                        "aucun downgrade", "pas une signature",
                        "Dry-run", "Compare-Version"] {
            assert!(update.contains(attendu),
                    "update.ps1 sans {attendu}");
        }
        for interdit in ["Invoke-WebRequest", "Invoke-RestMethod",
                         "http://", "https://"] {
            assert!(!update.contains(interdit),
                    "update.ps1 sans réseau : {interdit}");
        }
        assert!(update.contains("Assert-ExeVersionMatches"),
                "update.ps1 contrôle la version embarquée");
        // La vérification du paquet précède l'application.
        let verif = update.find("Integrite refusee").unwrap();
        let apply = update.find("Application, rollback").unwrap();
        assert!(verif < apply, "vérification avant application");
        // Désinstallation : update.ps1 et sauvegardes connus.
        let uninstall = include_str!("../packaging/uninstall.ps1");
        assert!(uninstall.contains("'update.ps1'"),
                "uninstall retire update.ps1");
        assert!(uninstall.contains("backup(-.+)?"),
                "uninstall retire les sauvegardes de mise à jour");
        assert!(uninstall.contains("$remaining = @(Get-ChildItem"),
                "uninstall dossier vide sans bug .Count StrictMode");
    }

    #[test]
    fn update_ps1_messages_bilingues_exhaustifs() {
        // Garde langue : tous les messages propres de
        // update.ps1 passent par L (anglais seulement si
        // PANDIA_UPDATE_LANG vaut exactement en, francais
        // d'origine sinon), comptes exacts pour qu'un
        // nouveau message non traduit casse le test.
        let update = include_str!("../packaging/update.ps1");
        assert!(update.contains(
            "$pandiaEn = ($env:PANDIA_UPDATE_LANG -ceq 'en')"));
        assert!(update.contains("function L([string]$Fr, [string]$En)"));
        assert!(update.contains("if ($pandiaEn) { return $En }"));
        assert!(update.contains("return $Fr"));
        for cmd in ["throw (L ", "Write-Host (L ", "Write-Warning (L ",
                    "Write-Step (L ", "Confirm-Action (L ",
                    "Read-Host (L "] {
            assert!(update.contains(cmd), "update.ps1 sans {cmd}");
        }
        // Aucun message direct non traduit : chaque
        // throw/Write-* suivi d'une chaine doit etre (L.
        for ligne in update.lines() {
            let t = ligne.trim_start();
            for cmd in ["throw \"", "throw '", "Write-Host \"",
                        "Write-Host '", "Write-Warning \"",
                        "Write-Warning '", "Write-Step \"",
                        "Confirm-Action \"", "Read-Host \""] {
                assert!(!t.starts_with(cmd),
                        "message non traduit : {ligne}");
            }
        }
        assert_eq!(update.matches("(L ").count(), 132);
        // Piege PowerShell : "$Path: ..." est lu comme un
        // prefixe de lecteur et casse l'analyse du script
        // entier ; il faut ${Path}: en anglais.
        for ligne in update.lines() {
            for var in ["$Path: ", "$Exe: ", "$Dir: ", "$What: ",
                        "$manifest: ", "$backupDir: "] {
                assert!(!ligne.contains(var),
                        "interpolation cassee : {ligne}");
            }
        }
        for attendu in ["Update finished", "Dry run finished",
                        "Cancelled: nothing was changed.",
                        "(yes/no)", "Update failed",
                        "Nothing changed."] {
            assert!(update.contains(attendu),
                    "update.ps1 sans {attendu}");
        }
        // Le relais pose la variable depuis la langue UI.
        let main = include_str!("main.rs");
        assert!(main.contains("\"PANDIA_UPDATE_LANG\""));
    }
}
