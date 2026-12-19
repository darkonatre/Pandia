//! Déclencheur de mise à jour locale façon IINA (menu Pandia >
//! Rechercher des mises à jour…) : aucun canal réseau n'est
//! inventé (UPDATE_MANIFEST_URL reste vide), l'utilisateur
//! choisit un paquet local assemblé par packaging/package.ps1,
//! Pandia vérifie version strictement supérieure et présence
//! des pièces d'intégrité, demande confirmation, puis se ferme
//! pendant qu'un relais PowerShell visible applique le paquet
//! via la copie installée de packaging/update.ps1, copiée en
//! temporaire puis supprimée par le relais (sauvegarde, vérification
//! SHA256, rollback automatique, relance). L'empreinte détecte
//! une copie corrompue, ce n'est pas une signature.

use crate::install::{update_available, UpdateChannel, Version};

/// Pièces obligatoires d'un paquet local avant tout relais.
/// La vérification complète des empreintes reste faite par
/// update.ps1 avant toute modification ; ici on refuse tôt et
/// clairement un dossier qui n'est pas un paquet.
pub const REQUIRED_PACKAGE_FILES: &[&str] = &[
    "VERSION.txt",
    "SHA256SUMS.txt",
    "update.ps1",
    "PandiaNeuf.exe",
    "libmpv-2.dll",
];

/// Lit la première ligne de VERSION.txt : « PandiaNeuf X.Y.Z »
/// exactement, comme package.ps1 l'écrit et update.ps1 l'exige.
pub fn parse_package_version(text: &str) -> Option<Version> {
    let line = text.lines().next()?.trim();
    let version = line.strip_prefix("PandiaNeuf ")?;
    if version.contains(char::is_whitespace) {
        return None;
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
    for required in REQUIRED_PACKAGE_FILES {
        if !present.contains(required) {
            return Err(format!(
                "Paquet incomplet : {required} absent. Choisis le dossier d'un paquet Pandia complet. Rien modifié."
            ));
        }
    }
    let candidate = parse_package_version(version_text).ok_or_else(|| {
        "VERSION.txt illisible : ce dossier n'est pas un paquet Pandia. Rien modifié."
            .to_string()
    })?;
    if candidate <= *current {
        return Err(format!(
            "Paquet {candidate} pas plus récent que Pandia {current} : aucune mise à jour, aucun retour en arrière. Rien modifié."
        ));
    }
    if !update_available(current, &candidate, UpdateChannel::Stable) {
        return Err(format!(
            "Paquet {candidate} en préversion : refusé en canal stable. Rien modifié."
        ));
    }
    Ok(candidate)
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
pub const HELPER_SCRIPT: &str = "\
$ErrorActionPreference = 'Stop'\n\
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
      throw 'Pandia ne s''est pas ferme apres 120 s : mise a jour annulee, rien modifie.'\n\
    }\n\
  }\n\
  $global:LASTEXITCODE = 0\n\
  & $env:PANDIA_UPDATE_SCRIPT -Apply -Yes -Relaunch -SourceDir $env:PANDIA_UPDATE_PACKAGE\n\
  if (-not $? -or $LASTEXITCODE -ne 0) { throw \"update.ps1 a echoue (code $LASTEXITCODE).\" }\n\
  Remove-Item -LiteralPath $env:PANDIA_UPDATE_SCRIPT -Force -ErrorAction SilentlyContinue\n\
} catch {\n\
  Write-Host ''\n\
  Write-Host \"Mise a jour Pandia : $($_.Exception.Message)\" -ForegroundColor Red\n\
  Write-Host 'La sauvegarde et le rollback sont geres par update.ps1. Appuie sur Entree pour fermer.'\n\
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
}
