//! Déclencheur de mise à jour locale façon IINA (menu Pandia >
//! Rechercher des mises à jour…) : quand le canal réseau
//! signé (`update_network`) n'est pas configuré — aucune
//! URL inventée, UPDATE_MANIFEST_URL reste vide — l'utilisateur
//! choisit un paquet local assemblé par packaging/package.ps1,
//! Pandia vérifie version strictement supérieure et présence
//! des pièces d'intégrité, demande confirmation, puis se ferme
//! pendant qu'un relais PowerShell visible applique le paquet
//! via la copie installée de packaging/update.ps1, copiée en
//! temporaire puis supprimée par le relais (sauvegarde, vérification
//! SHA256, rollback automatique, relance). L'empreinte détecte
//! une copie corrompue, ce n'est pas une signature.

use crate::install::{update_available, UpdateChannel, Version};

/// Raison affichée à l'utilisateur : français strictement
/// inchangé par défaut, anglais si `lang_en`. Les erreurs
/// système brutes interpolées ({e}, kind réseau) et les
/// notes/manifeste du paquet ne sont jamais traduits.
fn raison(lang_en: bool, fr: impl Into<String>, en: impl Into<String>) -> String {
    if lang_en { en.into() } else { fr.into() }
}

/// Pièces obligatoires d'un paquet local avant tout relais :
/// exactement la liste blanche de packaging/package.ps1
/// plus VERSION.txt et SHA256SUMS.txt, alignée sur le
/// contrat de packaging/update.ps1 pour ne jamais proposer
/// (notice, confirmation, fermeture) un paquet que le
/// script refuserait ensuite. La vérification complète des
/// empreintes reste faite par update.ps1 avant toute
/// modification ; ici on refuse tôt et clairement un
/// dossier qui n'est pas un paquet complet.
pub const REQUIRED_PACKAGE_FILES: &[&str] = &[
    "VERSION.txt",
    "SHA256SUMS.txt",
    "PandiaNeuf.exe",
    "libmpv-2.dll",
    "install.ps1",
    "uninstall.ps1",
    "update.ps1",
    "LICENCES.txt",
    "NOTICES-TIERS.txt",
    "panda.ico.b64.txt",
    "README.md",
];

/// Lit la première ligne de VERSION.txt : « PandiaNeuf X.Y.Z »
/// exactement, comme package.ps1 l'écrit et update.ps1 l'exige.
pub fn parse_package_version(text: &str) -> Option<Version> {
    let line = text.lines().next()?.trim();
    let version = line.strip_prefix("PandiaNeuf ")?;
    // Format strict X.Y.Z[-préversion], comme le regex de
    // update.ps1 : « 0.2 », « v0.2.0 » et « 0.2.0+build »,
    // acceptés par le parseur général, sont refusés ici
    // pour ne pas proposer un paquet voué au refus après
    // fermeture de Pandia.
    let (core, prerelease) = match version.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (version, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3
        || parts.iter().any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    if let Some(pre) = prerelease {
        if pre.is_empty()
            || !pre.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        {
            return None;
        }
    }
    Version::parse(version)
}

/// Verdict avant confirmation : version du paquet si elle est
/// proposable (strictement supérieure, canal stable donc pas
/// de préversion), sinon raison claire en français. Aucune
/// modification n'a lieu à ce stade.
pub fn assess_package(
    current: &Version,
    version_text: &str,
    present: &[&str],
) -> Result<Version, String> {
    assess_package_lang(current, version_text, present, false)
}

/// Même verdict que `assess_package`, raison d'erreur en
/// anglais si `lang_en` (français strictement identique
/// sinon).
pub fn assess_package_lang(
    current: &Version,
    version_text: &str,
    present: &[&str],
    lang_en: bool,
) -> Result<Version, String> {
    for required in REQUIRED_PACKAGE_FILES {
        if !present.contains(required) {
            return Err(raison(
                lang_en,
                format!("Paquet incomplet : {required} absent. Choisis le dossier d'un paquet Pandia complet. Rien modifié."),
                format!("Incomplete package: {required} is missing. Choose the folder of a complete Pandia package. Nothing changed."),
            ));
        }
    }
    let candidate = parse_package_version(version_text).ok_or_else(|| {
        raison(lang_en, "VERSION.txt illisible : ce dossier n'est pas un paquet Pandia. Rien modifié.", "VERSION.txt is unreadable: this folder is not a Pandia package. Nothing changed.")
            .to_string()
    })?;
    if candidate <= *current {
        return Err(raison(
            lang_en,
            format!("Paquet {candidate} pas plus récent que Pandia {current} : aucune mise à jour, aucun retour en arrière. Rien modifié."),
            format!("Package {candidate} is not newer than Pandia {current}: no update, no downgrade. Nothing changed."),
        ));
    }
    if !update_available(current, &candidate, UpdateChannel::Stable) {
        return Err(raison(
            lang_en,
            format!("Paquet {candidate} en préversion : refusé en canal stable. Rien modifié."),
            format!("Package {candidate} is a prerelease: refused on the stable channel. Nothing changed."),
        ));
    }
    Ok(candidate)
}

/// Bornes du dossier de paquets surveillé au démarrage :
/// un niveau de sous-dossiers seulement, jamais un balayage
/// récursif du disque, et un VERSION.txt minuscule.
pub const MAX_WATCHED_PACKAGES: usize = 64;
pub const MAX_VERSION_BYTES: u64 = 4096;

/// Notes de version du paquet, façon Sparkle/IINA : fichier
/// optionnel pour ne pas refuser les anciens paquets, mais
/// toujours produit par package.ps1 et couvert par
/// SHA256SUMS.txt. Première ligne « PandiaNeuf X.Y.Z »
/// exactement comme VERSION.txt, puis puces « - … ».
/// Le texte vient du paquet, donc non authentifié comme le
/// reste : lecture bornée, en-tête de version revérifié,
/// caractères de contrôle et marques bidi retirés, puces
/// bornées et dédupliquées, aucun lien rendu cliquable.
pub const RELEASE_NOTES_FILE: &str = "NOTES-VERSION.txt";
pub const MAX_RELEASE_NOTES_BYTES: u64 = 8192;
pub const MAX_RELEASE_NOTES: usize = 8;
pub const MAX_RELEASE_NOTE_CHARS: usize = 160;

pub fn parse_release_notes(text: &str, candidate: &Version) -> Vec<String> {
    let mut lines = text.strip_prefix('\u{feff}').unwrap_or(text).lines();
    let Some(header) = lines.next() else {
        return Vec::new();
    };
    if parse_package_version(header) != Some(candidate.clone()) {
        return Vec::new();
    }
    let mut notes: Vec<String> = Vec::new();
    for line in lines {
        let Some(bullet) = line.trim().strip_prefix("- ") else {
            continue;
        };
        let cleaned: String = bullet
            .chars()
            .filter(|c| {
                !c.is_control()
                    && !matches!(
                        c,
                        '\u{200b}'..='\u{200f}'
                            | '\u{202a}'..='\u{202e}'
                            | '\u{2066}'..='\u{2069}'
                            | '\u{feff}'
                    )
            })
            .collect();
        let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
        if cleaned.is_empty() {
            continue;
        }
        let truncated: String = if cleaned.chars().count() > MAX_RELEASE_NOTE_CHARS {
            let mut kept: String =
                cleaned.chars().take(MAX_RELEASE_NOTE_CHARS - 1).collect();
            kept.push('…');
            kept
        } else {
            cleaned
        };
        if !notes.contains(&truncated) {
            notes.push(truncated);
            if notes.len() >= MAX_RELEASE_NOTES {
                break;
            }
        }
    }
    notes
}

/// Extrait court du bandeau : deux premières puces au
/// maximum, jointes par un point médian. Vide si aucune
/// note valide, le bandeau garde alors sa forme d'avant.
pub fn release_notes_excerpt(notes: &[String]) -> String {
    release_notes_excerpt_lang(notes, false)
}

/// Même extrait que `release_notes_excerpt`, seul
/// l'habillage est traduit si `lang_en` : les notes du
/// paquet restent mot pour mot.
pub fn release_notes_excerpt_lang(notes: &[String], lang_en: bool) -> String {
    if notes.is_empty() {
        return raison(lang_en, "Aucune note fournie pour ce paquet.", "No notes provided for this package.").to_string();
    }
    raison(
        lang_en,
        format!(
            "Notes du paquet (non vérifiées) : {}",
            notes.iter().take(2).cloned().collect::<Vec<_>>().join(" · ")
        ),
        format!(
            "Package notes (unverified): {}",
            notes.iter().take(2).cloned().collect::<Vec<_>>().join(" · ")
        ),
    )
}

/// Meilleur paquet proposable d'un dossier surveillé :
/// version stable strictement supérieure la plus haute,
/// pièces complètes exigées pour chaque candidat (un
/// paquet plus récent mais incomplet ne masque pas un
/// paquet complet un peu moins récent, et n'est jamais
/// proposé). À version égale, le premier candidat dans
/// l'ordre fourni gagne (l'appelant trie les dossiers,
/// donc le choix est déterministe). Aucune application
/// automatique : ce verdict ne sert qu'à prévenir et à
/// pré-remplir le choix du menu, la confirmation et la
/// vérification complète restent celles du flux manuel.
pub fn choose_best_package<'a>(
    current: &Version,
    candidates: impl IntoIterator<Item = (&'a str, &'a str, &'a [&'a str])>,
) -> Option<(&'a str, Version)> {
    let mut best: Option<(&'a str, Version)> = None;
    for (dir, version_text, present) in candidates {
        if let Ok(version) = assess_package(current, version_text, present) {
            if best.as_ref().is_none_or(|(_, kept)| version > *kept) {
                best = Some((dir, version));
            }
        }
    }
    best
}

/// Bandeau de démarrage façon Sparkle/IINA : une version
/// ignorée explicitement (« Ignorer cette version ») ne
/// réapparaît plus au démarrage, mais une version encore
/// plus récente est proposée de nouveau, et le menu manuel
/// reste toujours disponible. Un texte illisible dans le
/// réglage n'ignore rien (jamais de silence inventé).
pub fn should_offer_update(candidate: &Version, ignored_text: &str) -> bool {
    match Version::parse(ignored_text.trim()) {
        Some(ignored) => ignored != *candidate,
        None => true,
    }
}

/// Action du bandeau décodée côté Rust : jamais une chaîne
/// libre interprétée au hasard dans l'interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateBannerAction {
    Install,
    Later,
    IgnoreVersion,
}

pub fn parse_banner_action(text: &str) -> Option<UpdateBannerAction> {
    match text {
        "install" => Some(UpdateBannerAction::Install),
        "later" => Some(UpdateBannerAction::Later),
        "ignore" => Some(UpdateBannerAction::IgnoreVersion),
        _ => None,
    }
}

fn normalize(path: &str) -> String {
    path.strip_prefix(r"\\?\")
        .unwrap_or(path)
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase()
}

/// Vrai si l'exécutable courant est la copie installée
/// (%LOCALAPPDATA%\Programs\PandiaNeuf\PandiaNeuf.exe), seule
/// cible que update.ps1 remplace. Une copie de développement
/// ne doit pas déclencher le remplacement de l'installée.
pub fn is_installed_exe(exe_path: &str, local_app_data: &str) -> bool {
    if local_app_data.trim().is_empty() {
        return false;
    }
    normalize(exe_path)
        == format!(
            "{}\\programs\\pandianeuf\\pandianeuf.exe",
            normalize(local_app_data)
        )
}

/// Le paquet ne doit pas être le dossier d'installation :
/// update.ps1 lancé depuis l'installation se remplacerait
/// lui-même (il le refuse aussi, défense en profondeur).

fn normalize_windows_path(path: &str) -> String {
    let mut normalized = path.trim().trim_matches('"')
        .replace('/', "\\").to_lowercase();
    if let Some(rest) = normalized.strip_prefix(r"\\?\") {
        normalized = rest.to_string();
    }
    while normalized.len() > 3 && normalized.ends_with('\\') {
        normalized.pop();
    }
    normalized
}

/// Dossier d'installation reel de l'executable courant.
/// Le dossier par defaut reste reconnu sans manifeste pour
/// les anciennes installations. Un dossier choisi n'est
/// reconnu que si le manifeste voisin nomme exactement ce
/// dossier et les fichiers de maintenance installes.
pub fn installed_dir_from_exe(
    exe_path: &str,
    local_app_data: &str,
    manifest: Option<&str>,
) -> Option<String> {
    let exe = normalize_windows_path(exe_path);
    let (parent, file) = exe.rsplit_once('\\')?;
    if file != "pandianeuf.exe" {
        return None;
    }
    if !local_app_data.trim().is_empty() {
        let default_dir = format!(
            "{}\\programs\\pandianeuf",
            normalize_windows_path(local_app_data));
        if parent == default_dir {
            return Some(parent.to_string());
        }
    }
    if !parent.ends_with("\\pandianeuf") {
        return None;
    }
    let manifest = manifest?.trim_start_matches('\u{feff}');
    let mut app = false;
    let mut version = false;
    let mut install_dir = None;
    let mut files = Vec::new();
    for line in manifest.lines() {
        if let Some((key, value)) = line.split_once('=') {
            match key.trim() {
                "app" => app = value.trim() == "PandiaNeuf",
                "version" => {
                    version = crate::install::Version::parse(value.trim())
                        .is_some();
                }
                "install_dir" => install_dir = Some(value.trim()),
                "file" => files.push(value.trim().to_lowercase()),
                _ => {}
            }
        }
    }
    if app && version
        && install_dir.map(normalize_windows_path).as_deref()
            == Some(parent)
        && ["pandianeuf.exe", "update.ps1", "uninstall.ps1"]
            .iter().all(|name| files.iter().any(|file| file == name))
    {
        Some(parent.to_string())
    } else {
        None
    }
}

pub fn package_is_current_install_dir(
    package_dir: &str,
    local_app_data: &str,
    current_install_dir: Option<&str>,
) -> bool {
    package_is_install_dir(package_dir, local_app_data)
        || current_install_dir.is_some_and(|dir| {
            normalize_windows_path(package_dir)
                == normalize_windows_path(dir)
        })
}

pub fn package_is_install_dir(package_dir: &str, local_app_data: &str) -> bool {
    if local_app_data.trim().is_empty() {
        return false;
    }
    normalize(package_dir)
        == format!(
            "{}\\programs\\pandianeuf",
            normalize(local_app_data)
        )
}

/// Relais PowerShell visible : attend la fermeture de CE
/// Pandia (PID + chemin d'exécutable, borne 120 s, jamais
/// d'arrêt forcé), puis applique le paquet. Tous les chemins
/// arrivent par variables d'environnement, jamais interpolés
/// dans le script : aucun guillemet de chemin ne peut casser
/// ou détourner la commande. Échec = fenêtre gardée ouverte
/// avec le message, rollback déjà fait par update.ps1.
/// Messages bilingues : anglais seulement si
/// `PANDIA_UPDATE_LANG` vaut exactement `en` (langue de
/// l'interface, transmise par `launch_update_relay`),
/// français strictement inchangé sinon. ASCII volontaire
/// (PowerShell 5.1 sans BOM) dans les deux langues ; les
/// messages propres à `update.ps1` restent ceux du script
/// installé, hors de ce relais.
pub const HELPER_SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'\n\
$pandiaEn = ($env:PANDIA_UPDATE_LANG -ceq 'en')\n\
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
  $p = Get-Process -Id ([int]$env:PANDIA_UPDATE_PID) -ErrorAction SilentlyContinue\n\
  if ($p) {\n\
    $path = $null\n\
    try { $path = $p.Path } catch { $path = $null }\n\
    if (-not $path -or $path -eq $env:PANDIA_UPDATE_EXE) {\n\
      if ($pandiaEn) { throw 'Pandia did not close after 120 s: update cancelled, nothing changed.' }\n\
      throw 'Pandia ne s''est pas ferme apres 120 s : mise a jour annulee, rien modifie.'\n\
    }\n\
  }\n\
  $global:LASTEXITCODE = 0\n\
  & $env:PANDIA_UPDATE_SCRIPT -Apply -Yes -Relaunch -SourceDir $env:PANDIA_UPDATE_PACKAGE -InstallDir $env:PANDIA_UPDATE_INSTALL_DIR\n\
  if (-not $? -or $LASTEXITCODE -ne 0) {\n\
    if ($pandiaEn) { throw \"update.ps1 failed (code $LASTEXITCODE).\" }\n\
    throw \"update.ps1 a echoue (code $LASTEXITCODE).\"\n\
  }\n\
  Remove-Item -LiteralPath $env:PANDIA_UPDATE_SCRIPT -Force -ErrorAction SilentlyContinue\n\
} catch {\n\
  $pandiaError = $_.Exception.Message\n\
  Write-Host ''\n\
  if ($pandiaEn) { Write-Host \"Pandia update: $pandiaError\" -ForegroundColor Red } else { Write-Host \"Mise a jour Pandia : $pandiaError\" -ForegroundColor Red }\n\
  if ($pandiaEn) { Write-Host 'The backup and rollback are handled by update.ps1. Press Enter to close.' } else { Write-Host 'La sauvegarde et le rollback sont geres par update.ps1. Appuie sur Entree pour fermer.' }\n\
  [void](Read-Host)\n\
  Remove-Item -LiteralPath $env:PANDIA_UPDATE_SCRIPT -Force -ErrorAction SilentlyContinue\n\
  exit 1\n\
}\n";

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    #[test]
    fn version_paquet_stricte() {
        assert_eq!(parse_package_version("PandiaNeuf 0.2.0\n"), Some(v("0.2.0")));
        assert_eq!(parse_package_version("PandiaNeuf 0.2.0-beta.1"), Some(v("0.2.0-beta.1")));
        assert_eq!(parse_package_version("0.2.0"), None);
        assert_eq!(parse_package_version("PandiaNeuf 0.2.0 extra"), None);
        assert_eq!(parse_package_version(""), None);
        assert_eq!(parse_package_version("Autre 9.9.9"), None);
        // Aligné update.ps1 : pas de forme courte, pas de
        // préfixe v, pas de métadonnées +build.
        assert_eq!(parse_package_version("PandiaNeuf 0.2"), None);
        assert_eq!(parse_package_version("PandiaNeuf v0.2.0"), None);
        assert_eq!(parse_package_version("PandiaNeuf 0.2.0+build"), None);
        assert_eq!(parse_package_version("PandiaNeuf 0.2.0-"), None);
    }

    #[test]
    fn verdict_paquet_superieur_complet_seulement() {
        let all = REQUIRED_PACKAGE_FILES;
        assert_eq!(
            assess_package(&v("0.1.0"), "PandiaNeuf 0.2.0", all).unwrap(),
            v("0.2.0")
        );
        // Même version / plus ancien : refus, pas de downgrade.
        assert!(assess_package(&v("0.2.0"), "PandiaNeuf 0.2.0", all).is_err());
        assert!(assess_package(&v("0.2.0"), "PandiaNeuf 0.1.0", all).is_err());
        // Préversion refusée en canal stable.
        assert!(assess_package(&v("0.1.0"), "PandiaNeuf 0.2.0-beta.1", all).is_err());
        // Pièce manquante nommée.
        let partial: Vec<&str> = all.iter().copied().filter(|n| *n != "SHA256SUMS.txt").collect();
        let err = assess_package(&v("0.1.0"), "PandiaNeuf 0.2.0", &partial).unwrap_err();
        assert!(err.contains("SHA256SUMS.txt"), "{err}");
        // VERSION illisible.
        assert!(assess_package(&v("0.1.0"), "n'importe quoi", all).is_err());
    }

    #[test]
    fn dossier_surveille_meilleur_paquet_complet() {
        let all = REQUIRED_PACKAGE_FILES;
        let partial: Vec<&str> = all.iter().copied().filter(|n| *n != "libmpv-2.dll").collect();
        let candidates: Vec<(&str, &str, &[&str])> = vec![
            ("D:\\paquets\\ancien", "PandiaNeuf 0.1.0", all),
            ("D:\\paquets\\v02", "PandiaNeuf 0.2.0", all),
            // Plus récent mais incomplet : jamais proposé,
            // et il ne masque pas le 0.2.0 complet.
            ("D:\\paquets\\v03-incomplet", "PandiaNeuf 0.3.0", &partial),
            // Préversion plus haute : refusée en canal stable.
            ("D:\\paquets\\v04-beta", "PandiaNeuf 0.4.0-beta.1", all),
            ("D:\\paquets\\illisible", "n'importe quoi", all),
        ];
        let (dir, version) = choose_best_package(&v("0.1.0"), candidates).unwrap();
        assert_eq!(dir, "D:\\paquets\\v02");
        assert_eq!(version, v("0.2.0"));
        // Rien de plus récent : aucun verdict, pas de bruit.
        assert!(choose_best_package(&v("0.2.0"), [
            ("D:\\paquets\\v02", "PandiaNeuf 0.2.0", all),
        ]).is_none());
        assert!(choose_best_package(&v("0.1.0"), []).is_none());
        // Égalité : premier dans l'ordre fourni (trié par
        // l'appelant), choix déterministe.
        let (dir, _) = choose_best_package(&v("0.1.0"), [
            ("D:\\paquets\\a", "PandiaNeuf 0.2.0", all),
            ("D:\\paquets\\b", "PandiaNeuf 0.2.0", all),
        ]).unwrap();
        assert_eq!(dir, "D:\\paquets\\a");
    }

    #[test]
    fn bandeau_version_ignoree_seulement() {
        // Rien ignoré ou texte illisible : proposé.
        assert!(should_offer_update(&v("0.2.0"), ""));
        assert!(should_offer_update(&v("0.2.0"), "n'importe quoi"));
        // Exactement cette version ignorée : silence au
        // démarrage (le menu manuel reste libre).
        assert!(!should_offer_update(&v("0.2.0"), "0.2.0"));
        assert!(!should_offer_update(&v("0.2.0"), " 0.2.0 "));
        // Plus récente que l'ignorée : proposée de nouveau.
        assert!(should_offer_update(&v("0.3.0"), "0.2.0"));
        // Actions du bandeau strictement décodées.
        assert_eq!(parse_banner_action("install"), Some(UpdateBannerAction::Install));
        assert_eq!(parse_banner_action("later"), Some(UpdateBannerAction::Later));
        assert_eq!(parse_banner_action("ignore"), Some(UpdateBannerAction::IgnoreVersion));
        assert_eq!(parse_banner_action(""), None);
        assert_eq!(parse_banner_action("INSTALL"), None);
    }

    #[test]
    fn notes_de_version_bornees_et_assainies() {
        let text = "PandiaNeuf 0.2.0\n\
                    - Première nouveauté\u{202e} piégée\n\
                    ligne libre ignorée\n\
                    - Première nouveauté piégée\n\
                    - Deuxième nouveauté\n\
                    - \n";
        let notes = parse_release_notes(text, &v("0.2.0"));
        assert_eq!(
            notes,
            vec![
                "Première nouveauté piégée".to_string(),
                "Deuxième nouveauté".to_string(),
            ]
        );
assert_eq!(
            release_notes_excerpt(&notes),
            "Notes du paquet (non vérifiées) : Première nouveauté piégée · Deuxième nouveauté"
        );
        assert_eq!(
            release_notes_excerpt(&[]),
            "Aucune note fournie pour ce paquet."
        );
        // En-tête d'une autre version : rien n'est montré,
        // jamais les notes d'un autre paquet.
        assert!(parse_release_notes(text, &v("0.3.0")).is_empty());
        assert!(parse_release_notes("", &v("0.2.0")).is_empty());
        // Bornes : huit puces, cent soixante caractères.
        let mut long = String::from("PandiaNeuf 0.2.0\n");
        for i in 0..12 {
            long.push_str(&format!("- note {i} {}\n", "x".repeat(300)));
        }
        let notes = parse_release_notes(&long, &v("0.2.0"));
        assert_eq!(notes.len(), MAX_RELEASE_NOTES);
        assert!(notes
            .iter()
            .all(|n| n.chars().count() <= MAX_RELEASE_NOTE_CHARS));
        // Le fichier versionné concorde avec la version
        // réelle et porte de vraies puces.
        let shipped = include_str!("../packaging/NOTES-VERSION.txt");
        let current = Version::parse(crate::about::version()).unwrap();
        let shipped_notes = parse_release_notes(shipped, &current);
        assert!(shipped_notes.len() >= 5);
        // Pas de dérive entre les notes du paquet et
        // celles de la fenêtre À propos de cette version.
        assert_eq!(shipped_notes[0], crate::about::content(false).notes[0]);
    }

    #[test]
    fn seule_la_copie_installee_declenche() {
        let lad = r"C:\Users\x\AppData\Local";
        assert!(is_installed_exe(
            r"C:\Users\x\AppData\Local\Programs\PandiaNeuf\PandiaNeuf.exe", lad));
        assert!(is_installed_exe(
            r"c:/users/x/appdata/local/programs/pandianeuf/pandianeuf.exe", lad));
        assert!(!is_installed_exe(r"D:\dev\Pandia\pandia-neuf\target\release\PandiaNeuf.exe", lad));
        assert!(!is_installed_exe(
            r"C:\Users\x\AppData\Local\Programs\PandiaNeuf\Autre.exe", lad));
        assert!(!is_installed_exe(r"C:\x\PandiaNeuf.exe", ""));
        assert!(package_is_install_dir(
            r"C:\Users\x\AppData\Local\Programs\PandiaNeuf\", lad));
        assert!(!package_is_install_dir(r"D:\paquets\PandiaNeuf-0.2.0", lad));
        let manifest = "app=PandiaNeuf\nversion=0.1.0\ninstall_dir=D:\\Applications\\PandiaNeuf\nfile=PandiaNeuf.exe\nfile=update.ps1\nfile=uninstall.ps1\n";
        assert_eq!(installed_dir_from_exe(
            r"D:\Applications\PandiaNeuf\PandiaNeuf.exe", lad,
            Some(manifest)).as_deref(),
            Some(r"d:\applications\pandianeuf"));
        assert!(installed_dir_from_exe(
            r"D:\Applications\PandiaNeuf\PandiaNeuf.exe", lad,
            None).is_none());
        assert!(package_is_current_install_dir(
            r"D:\Applications\PandiaNeuf", lad,
            Some(r"d:\applications\pandianeuf")));
        // Préfixe canonique Windows \\?\ toléré.
        assert!(is_installed_exe(
            r"\\?\C:\Users\x\AppData\Local\Programs\PandiaNeuf\PandiaNeuf.exe", lad));
    }

    #[test]
    fn relais_borne_sans_interpolation_de_chemin() {
        // Chemins par environnement seulement, attente bornée,
        // aucun arrêt forcé, échec gardé visible.
        for attendu in [
            "$env:PANDIA_UPDATE_PID",
            "$env:PANDIA_UPDATE_EXE",
            "$env:PANDIA_UPDATE_SCRIPT",
            "$env:PANDIA_UPDATE_PACKAGE",
            "$env:PANDIA_UPDATE_INSTALL_DIR",
            "-InstallDir $env:PANDIA_UPDATE_INSTALL_DIR",
            "AddSeconds(120)",
            "-Apply -Yes -Relaunch",
            // $LASTEXITCODE vaut $null apres un script sans appel
            // natif ni exit : sans initialisation, un succes
            // etait annonce comme un echec (code vide).
            "$global:LASTEXITCODE = 0",
            "Read-Host",
        ] {
            assert!(HELPER_SCRIPT.contains(attendu), "relais sans {attendu}");
        }
        for interdit in ["Stop-Process", "taskkill", "Invoke-WebRequest", "http"] {
            assert!(!HELPER_SCRIPT.contains(interdit), "relais avec {interdit}");
        }
    }

    #[test]
    fn relais_bilingue_langue_par_environnement() {
        // Anglais seulement si la variable vaut exactement
        // 'en' (-ceq, sensible à la casse) ; langue lue
        // avant le try, ASCII volontaire PowerShell 5.1.
        assert!(HELPER_SCRIPT.contains("$pandiaEn = ($env:PANDIA_UPDATE_LANG -ceq 'en')"));
        assert!(
            HELPER_SCRIPT.find("PANDIA_UPDATE_LANG").unwrap()
                < HELPER_SCRIPT.find("try {").unwrap()
        );
        assert!(HELPER_SCRIPT.is_ascii());
        // Chaque message visible : branche anglaise gardée
        // par $pandiaEn, français d'origine mot pour mot
        // en repli (throw français atteint seulement si
        // la branche anglaise n'a pas jeté).
        for attendu in [
            "if ($pandiaEn) { throw 'Pandia did not close after 120 s: update cancelled, nothing changed.' }\nthrow 'Pandia ne s''est pas ferme apres 120 s : mise a jour annulee, rien modifie.'",
            "if ($pandiaEn) { throw \"update.ps1 failed (code $LASTEXITCODE).\" }\nthrow \"update.ps1 a echoue (code $LASTEXITCODE).\"",
            "if ($pandiaEn) { Write-Host \"Pandia update: $pandiaError\" -ForegroundColor Red } else { Write-Host \"Mise a jour Pandia : $pandiaError\" -ForegroundColor Red }",
            "if ($pandiaEn) { Write-Host 'The backup and rollback are handled by update.ps1. Press Enter to close.' } else { Write-Host 'La sauvegarde et le rollback sont geres par update.ps1. Appuie sur Entree pour fermer.' }",
        ] {
            assert!(HELPER_SCRIPT.contains(attendu), "relais sans {attendu}");
        }
        // Exhaustivité : les paires ci-dessus sont TOUS
        // les messages visibles du script. Tout ajout
        // casse un compte et force à l'ajouter aux
        // paires. Seul Write-Host non gardé : la ligne
        // vide ; les 4 autres sont les branches
        // if/else $pandiaEn des deux paires Write-Host.
        // Côté throw : 2 anglais gardés par $pandiaEn,
        // chacun suivi de son français en repli (paire
        // épinglée ci-dessus), soit 4 au total.
        assert_eq!(HELPER_SCRIPT.matches("Write-Host").count(), 5);
        assert_eq!(HELPER_SCRIPT.matches("Write-Host ''").count(), 1);
        assert_eq!(
            HELPER_SCRIPT.matches("if ($pandiaEn) { Write-Host").count()
                + HELPER_SCRIPT.matches("else { Write-Host").count(),
            4
        );
        assert_eq!(HELPER_SCRIPT.matches("throw ").count(), 4);
        assert_eq!(
            HELPER_SCRIPT.matches("if ($pandiaEn) { throw ").count(),
            2
        );
        // Branchement unique dans launch_update_relay :
        // la langue vient de l'interface, transmise par
        // l'environnement comme les chemins, jamais
        // interpolée dans le script.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        let branchement = ".env(\n            \"PANDIA_UPDATE_LANG\",\n            if app.get_lang_en() { \"en\" } else { \"fr\" },\n        )";
        assert_eq!(main.matches(branchement).count(), 1);
        assert_eq!(main.matches("\"PANDIA_UPDATE_LANG\"").count(), 1);
    }

    #[test]
    fn raisons_anglaises_et_francais_exact() {
        let all = REQUIRED_PACKAGE_FILES;
        let partial: Vec<&str> =
            all.iter().copied().filter(|n| *n != "SHA256SUMS.txt").collect();
        // Paquet incomplet : FR exact inchangé, EN dit la
        // même chose autrement, pièce nommée dans les deux.
        let fr = assess_package(&v("0.1.0"), "PandiaNeuf 0.2.0", &partial).unwrap_err();
        assert_eq!(
            fr,
            "Paquet incomplet : SHA256SUMS.txt absent. Choisis le dossier d'un paquet Pandia complet. Rien modifié."
        );
        assert_eq!(
            assess_package_lang(&v("0.1.0"), "PandiaNeuf 0.2.0", &partial, false)
                .unwrap_err(),
            fr
        );
        let en =
            assess_package_lang(&v("0.1.0"), "PandiaNeuf 0.2.0", &partial, true)
                .unwrap_err();
        assert!(!en.is_empty() && en != fr && en.contains("SHA256SUMS.txt"), "{en}");
        // VERSION illisible.
        let fr = assess_package(&v("0.1.0"), "n'importe quoi", all).unwrap_err();
        assert_eq!(
            fr,
            "VERSION.txt illisible : ce dossier n'est pas un paquet Pandia. Rien modifié."
        );
        let en = assess_package_lang(&v("0.1.0"), "n'importe quoi", all, true)
            .unwrap_err();
        assert!(!en.is_empty() && en != fr, "{en}");
        // Pas plus récent : versions présentes dans les deux.
        let fr = assess_package(&v("0.2.0"), "PandiaNeuf 0.2.0", all).unwrap_err();
        assert_eq!(
            fr,
            "Paquet 0.2.0 pas plus récent que Pandia 0.2.0 : aucune mise à jour, aucun retour en arrière. Rien modifié."
        );
        let en = assess_package_lang(&v("0.2.0"), "PandiaNeuf 0.2.0", all, true)
            .unwrap_err();
        assert!(!en.is_empty() && en != fr && en.contains("0.2.0"), "{en}");
        // Préversion en canal stable.
        let fr =
            assess_package(&v("0.1.0"), "PandiaNeuf 0.2.0-beta.1", all).unwrap_err();
        assert_eq!(
            fr,
            "Paquet 0.2.0-beta.1 en préversion : refusé en canal stable. Rien modifié."
        );
        let en =
            assess_package_lang(&v("0.1.0"), "PandiaNeuf 0.2.0-beta.1", all, true)
                .unwrap_err();
        assert!(!en.is_empty() && en != fr && en.contains("0.2.0-beta.1"), "{en}");
        // Extrait de notes : habillage traduit, notes du
        // paquet jamais traduites.
        let notes = vec!["Nouveauté gardée telle quelle".to_string()];
        assert_eq!(
            release_notes_excerpt_lang(&notes, false),
            "Notes du paquet (non vérifiées) : Nouveauté gardée telle quelle"
        );
        assert_eq!(
            release_notes_excerpt_lang(&notes, true),
            "Package notes (unverified): Nouveauté gardée telle quelle"
        );
        assert_eq!(
            release_notes_excerpt_lang(&[], true),
            "No notes provided for this package."
        );
    }
}
