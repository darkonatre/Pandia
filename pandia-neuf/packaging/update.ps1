<#
.SYNOPSIS
    Met a jour PandiaNeuf depuis un paquet local verifie, avec
    sauvegarde et rollback. Aucun acces reseau.

.DESCRIPTION
    Script prudent, en ASCII volontairement (encodage PowerShell 5.1) :
    - SANS -Apply : dry-run, affiche le plan et ne touche a rien.
    - Source : un paquet assemble par package.ps1 (VERSION.txt +
      SHA256SUMS.txt obligatoires, verifies avant toute
      modification, dry-run compris). Version du paquet
      strictement superieure a la version installee, sinon refus
      (jamais de downgrade silencieux).
    - AVEC -Apply : sauvegarde des fichiers connus installes dans
      .update-backup-<ancienne version> (jamais ecrasee), copie du
      paquet en .update-staging-<nouvelle version> reverifiee par
      empreintes, remplacement, verification des empreintes
      installees, manifeste mis a jour. Tout echec apres la
      sauvegarde declenche un rollback automatique depuis la
      sauvegarde, puis l'erreur est relancee franchement.
    - -Rollback : restaure la sauvegarde la plus recente
      (.update-backup-*) et remet le manifeste a son ancienne
      version. La sauvegarde est conservee.
    - Migration identite Shell : les raccourcis Bureau/Menu
      demarrer existants PandiaNeuf.lnk dont la cible verifiee
      est l'executable installe recoivent (ou retrouvent)
      l'AppUserModelID stable Pandia.PandiaNeuf, pose et relu,
      sans etre recrees. Raccourci absent, lien, ou cible
      etrangere : intouche, signale. Aucun scan du profil,
      aucun epinglage inconnu touche : un epinglage barre des
      taches d'avant cette identite se desepingle/reepingle a
      la main apres la premiere mise a jour qui la pose.
    - Cle Applications (Jump List) synchronisee a la mise a
      jour et au rollback : chemin/icone a jour, sans jamais
      ajouter de SupportedTypes (un SupportedTypes vide ou
      complet deja enregistre est conserve tel quel, aucun
      type ajoute ni retire, message exact selon l'etat
      relu) ni NoOpenWith, aucun
      UserChoice. Cle etrangere/partielle = refus avant
      modification, snapshot/restauration en echec.
    - -Relaunch : relance PandiaNeuf apres une mise a jour reussie.
    - Ne supprime rien hors le staging de cette mise a jour
      (fichiers connus verifies un a un). N'arrete aucun
      processus : si PandiaNeuf tourne depuis le dossier
      d'installation, il refuse et demande de le fermer.
    - Langue des messages : francais par defaut, anglais si
      la variable PANDIA_UPDATE_LANG vaut exactement en
      (posee par le relais depuis la langue de l'interface).
      Message language: French by default, English when
      PANDIA_UPDATE_LANG is exactly en.
    - Honnete : SHA256SUMS detecte une copie corrompue, ce n'est
      pas une signature. Le canal de telechargement automatique
      n'est pas branche (aucune URL inventee) : ce script applique
      un paquet deja present sur le disque.

.EXAMPLE
    .\update.ps1 -SourceDir D:\chemin\vers\PandiaNeuf-0.2.0
    Affiche le plan (dry-run), ne modifie rien.

.EXAMPLE
    .\update.ps1 -Apply -Relaunch -SourceDir D:\chemin\vers\PandiaNeuf-0.2.0
    Met a jour apres confirmation, puis relance PandiaNeuf.

.EXAMPLE
    .\update.ps1 -Apply -Rollback
    Restaure la sauvegarde la plus recente.
#>
[CmdletBinding(SupportsShouldProcess = $true, ConfirmImpact = 'High')]
param(
    [switch]$Apply,
    [switch]$Yes,
    # Dossier du paquet (VERSION.txt + SHA256SUMS.txt). Defaut :
    # le dossier du script s'il est lui-meme un paquet.
    [string]$SourceDir = '',
    # Restaure la sauvegarde la plus recente au lieu de mettre a jour.
    [switch]$Rollback,
    # Relance PandiaNeuf apres une mise a jour reussie.
    [switch]$Relaunch,
    # Dossier exact PandiaNeuf, sinon registre puis defaut.
    [string]$InstallDir = ''
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Langue des messages : anglais seulement si PANDIA_UPDATE_LANG
# vaut exactement en (posee par le relais depuis la langue de
# l'interface), francais d'origine mot pour mot sinon. ASCII
# volontaire dans les deux langues (PowerShell 5.1).
$pandiaEn = ($env:PANDIA_UPDATE_LANG -ceq 'en')
function L([string]$Fr, [string]$En) {
    if ($pandiaEn) { return $En }
    return $Fr
}

$AppName = 'PandiaNeuf'
$ExeName = 'PandiaNeuf.exe'
# Fichiers connus de l'installation (liste blanche fermee).
$KnownFiles = @($ExeName, 'libmpv-2.dll', 'panda.ico', 'panda.png',
    'uninstall.ps1', 'update.ps1', 'LICENCES.txt', 'NOTICES-TIERS.txt',
    'install-manifest.txt')
# Fichiers pouvant figurer dans SHA256SUMS.txt d'un paquet.
$PackageNames = @($ExeName, 'libmpv-2.dll', 'install.ps1',
    'uninstall.ps1', 'update.ps1', 'LICENCES.txt', 'NOTICES-TIERS.txt',
    'panda.ico.b64.txt', 'README.md', 'VERSION.txt', 'NOTES-VERSION.txt',
    'portable.txt')
# Fichiers du paquet copies dans l'installation.
$CopyNames = @($ExeName, 'libmpv-2.dll', 'uninstall.ps1',
    'update.ps1', 'LICENCES.txt', 'NOTICES-TIERS.txt')

# Identite Shell stable (jump_list.rs cote application,
# install.ps1 cote raccourcis) : meme AppUserModelID sur
# processus et raccourcis Bureau/Menu demarrer.
$AppUserModelId = 'Pandia.PandiaNeuf'
$ApplicationsKey = "HKCU:\Software\Classes\Applications\$ExeName"
# Extensions proposees, alignees sur install.ps1/install.rs :
# validation du SupportedTypes existant seulement, la mise a
# jour n'enregistre jamais d'associations nouvelles.
$AssociationExts = @('.mkv', '.mp4', '.m4v', '.avi', '.mov',
    '.webm', '.wmv', '.flv', '.ts', '.m2ts', '.mpg', '.mpeg',
    '.3gp', '.mp3', '.flac', '.ogg', '.oga', '.m4a', '.wav',
    '.opus', '.aac', '.wma', '.m3u', '.m3u8', '.pls')

function Initialize-ShortcutAppIdHelper {
    # Meme aide COM bornee qu'install.ps1 (scripts
    # autonomes : install.ps1 n'est pas installe, l'aide
    # est donc dupliquee ici, code fixe, aucun parametre
    # interpole, chemins passes en arguments).
    if ('PandiaNeufShell.ShortcutAppId' -as [type]) { return }
    $code = @'
using System;
using System.Runtime.InteropServices;

namespace PandiaNeufShell
{
    [ComImport, Guid("00021401-0000-0000-C000-000000000046")]
    class ShellLink { }

    [ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown),
     Guid("0000010B-0000-0000-C000-000000000046")]
    interface IPersistFile
    {
        void GetClassID(out Guid classId);
        [PreserveSig] int IsDirty();
        void Load([MarshalAs(UnmanagedType.LPWStr)] string fileName, uint mode);
        void Save([MarshalAs(UnmanagedType.LPWStr)] string fileName, bool remember);
        void SaveCompleted([MarshalAs(UnmanagedType.LPWStr)] string fileName);
        void GetCurFile([MarshalAs(UnmanagedType.LPWStr)] out string fileName);
    }

    [StructLayout(LayoutKind.Sequential)]
    struct PropertyKey
    {
        public Guid fmtid;
        public uint pid;
    }

    // Contrat x64 : PROPVARIANT fait 24 octets
    // (vt offset 0, reserves, union 16 octets a
    // l'offset 8). Une taille de 16 tronquerait la structure
    // passee a IPropertyStore/PropVariantClear.
    [StructLayout(LayoutKind.Explicit, Size = 24)]
    struct PropVariant
    {
        [FieldOffset(0)] public ushort vt;
        [FieldOffset(8)] public IntPtr pwszVal;
    }

    [ComImport, InterfaceType(ComInterfaceType.InterfaceIsIUnknown),
     Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99")]
    interface IPropertyStore
    {
        void GetCount(out uint count);
        void GetAt(uint index, out PropertyKey key);
        void GetValue(ref PropertyKey key, out PropVariant value);
        void SetValue(ref PropertyKey key, ref PropVariant value);
        void Commit();
    }

    public static class ShortcutAppId
    {
        // PKEY_AppUserModel_ID = System.AppUserModel.ID,
        // GUID documente par Microsoft, pid 5.
        static PropertyKey AppIdKey()
        {
            PropertyKey key;
            key.fmtid = new Guid("9F4C2855-9F79-4E39-A8AB-E1D42DE1D5F3");
            key.pid = 5;
            return key;
        }

        [DllImport("ole32.dll")]
        static extern int PropVariantClear(ref PropVariant value);

        public static void Set(string path, string appId)
        {
            object link = new ShellLink();
            try
            {
                IPersistFile file = (IPersistFile)link;
                file.Load(path, 2);
                IPropertyStore store = (IPropertyStore)link;
                PropertyKey key = AppIdKey();
                PropVariant value = new PropVariant();
                value.vt = 31; // VT_LPWSTR
                value.pwszVal = Marshal.StringToCoTaskMemUni(appId);
                try
                {
                    store.SetValue(ref key, ref value);
                    store.Commit();
                }
                finally
                {
                    Marshal.FreeCoTaskMem(value.pwszVal);
                }
                file.Save(path, true);
            }
            finally
            {
                Marshal.FinalReleaseComObject(link);
            }
            string readBack = Get(path);
            if (!string.Equals(readBack, appId, StringComparison.Ordinal))
            {
                throw new InvalidOperationException(
                    (Environment.GetEnvironmentVariable(
                        "PANDIA_UPDATE_LANG") == "en"
                        ? "AppUserModelID read back differs from the requested one on "
                        : "AppUserModelID relu different de celui demande sur ")
                    + path);
            }
        }

        public static string Get(string path)
        {
            object link = new ShellLink();
            try
            {
                IPersistFile file = (IPersistFile)link;
                file.Load(path, 0);
                IPropertyStore store = (IPropertyStore)link;
                PropertyKey key = AppIdKey();
                PropVariant value;
                store.GetValue(ref key, out value);
                try
                {
                    if (value.vt != 31 || value.pwszVal == IntPtr.Zero)
                    {
                        return null;
                    }
                    return Marshal.PtrToStringUni(value.pwszVal);
                }
                finally
                {
                    PropVariantClear(ref value);
                }
            }
            finally
            {
                Marshal.FinalReleaseComObject(link);
            }
        }
    }
}
'@
    Add-Type -TypeDefinition $code -Language CSharp -ErrorAction Stop
}

function Get-ShortcutCandidates {
    # Deux emplacements exacts, aucun scan du profil :
    # Bureau et Menu demarrer de l'utilisateur courant.
    $candidates = @()
    foreach ($folder in @('Desktop', 'Programs')) {
        $dir = [System.Environment]::GetFolderPath($folder)
        if ($dir) {
            $candidates += Join-Path $dir 'PandiaNeuf.lnk'
        }
    }
    return $candidates
}

function Test-ShortcutBelongsToPandia([string]$ShortcutPath,
        [string]$InstallDir) {
    # Appartenance prouvee, jamais supposee : fichier
    # regulier (lien reparse refuse), cible lue par
    # WScript.Shell egale exactement a l'executable
    # installe. Cible relative rejetee explicitement
    # (jamais resolue contre le dossier courant, qui
    # pourrait la faire coincider par hasard). Tout le
    # reste est etranger : intouche, signale.
    if (-not (Test-Path -LiteralPath $ShortcutPath -PathType Leaf)) {
        return $false
    }
    $item = Get-Item -LiteralPath $ShortcutPath -Force
    if ($item.Attributes -band
            [System.IO.FileAttributes]::ReparsePoint) {
        return $false
    }
    try {
        $shell = New-Object -ComObject WScript.Shell
        $target = $shell.CreateShortcut($ShortcutPath).TargetPath
        if ([string]::IsNullOrWhiteSpace($target)) { return $false }
        $target = [System.Environment]::ExpandEnvironmentVariables(
            $target)
        if (-not [System.IO.Path]::IsPathRooted($target)) {
            return $false
        }
        $targetFull = [System.IO.Path]::GetFullPath($target)
        $exeFull = [System.IO.Path]::GetFullPath(
            (Join-Path $InstallDir $ExeName))
        return ($targetFull -ieq $exeFull)
    } catch {
        return $false
    }
}

function Test-ShortcutAppIdPreflight([string]$TargetExe) {
    # Meme preflight borne qu'install.ps1 : raccourci
    # temporaire unique, identifiant pose et relu,
    # nettoyage du seul temporaire cree. Echec = refus
    # avant modification.
    Initialize-ShortcutAppIdHelper
    $tempRoot = [System.IO.Path]::GetFullPath(
        [System.IO.Path]::GetTempPath()).TrimEnd('\')
    $dirName = 'PandiaNeuf-preflight-' +
        [System.Guid]::NewGuid().ToString('N')
    $dir = Join-Path $tempRoot $dirName
    $shortcut = Join-Path $dir 'PandiaNeuf-preflight.lnk'
    $createdDir = $false
    try {
        New-Item -ItemType Directory -Path $dir -ErrorAction Stop |
            Out-Null
        $createdDir = $true
        $shell = New-Object -ComObject WScript.Shell
        $link = $shell.CreateShortcut($shortcut)
        $link.TargetPath = $TargetExe
        $link.WorkingDirectory = $dir
        $link.IconLocation = "$TargetExe,0"
        $link.Description = 'Preflight PandiaNeuf'
        $link.Save()
        [PandiaNeufShell.ShortcutAppId]::Set(
            $shortcut, $AppUserModelId)
    } catch {
        throw (L "Preflight raccourcis (COM/AppUserModelID) echoue avant toute modification, operation refusee : $($_.Exception.Message)" "Shortcut preflight (COM/AppUserModelID) failed before any change, operation refused: $($_.Exception.Message)")
    } finally {
        try {
            if ($createdDir -and
                    (Split-Path -Parent $shortcut) -ieq $dir -and
                    (Split-Path -Leaf $shortcut) -ieq
                        'PandiaNeuf-preflight.lnk' -and
                    (Test-Path -LiteralPath $shortcut -PathType Leaf)) {
                Remove-Item -LiteralPath $shortcut -Force `
                    -ErrorAction Stop
            }
            if ($createdDir -and
                    (Split-Path -Parent $dir) -ieq $tempRoot -and
                    (Split-Path -Leaf $dir) -eq $dirName -and
                    (Test-Path -LiteralPath $dir -PathType Container) -and
                    @(Get-ChildItem -LiteralPath $dir -Force).Count -eq 0) {
                Remove-Item -LiteralPath $dir -Force -ErrorAction Stop
            }
        } catch {
            Write-Warning (L "Preflight : temporaire conserve ($dir) : $($_.Exception.Message)" "Preflight: temporary file kept ($dir): $($_.Exception.Message)")
        }
    }
}

function Repair-ShortcutAppUserModelIds([string]$InstallDir) {
    # Migration : repose l'identite sur les raccourcis
    # existants appartenant a Pandia (cible verifiee),
    # sans les recreer (cible, icone, arguments et
    # epinglages derives intouches) et sans toucher un
    # raccourci absent, lien ou etranger, signale.
    foreach ($shortcut in Get-ShortcutCandidates) {
        if (-not (Test-Path -LiteralPath $shortcut)) {
            continue
        }
        if (-not (Test-ShortcutBelongsToPandia $shortcut $InstallDir)) {
            Write-Warning (L "Raccourci intouche (lien, cible relative/illisible ou etrangere a Pandia installe) : $shortcut" "Shortcut untouched (link, relative/unreadable target, or not belonging to installed Pandia): $shortcut")
            continue
        }
        Initialize-ShortcutAppIdHelper
        [PandiaNeufShell.ShortcutAppId]::Set(
            $shortcut, $AppUserModelId)
        Write-Host (L "AppUserModelID $AppUserModelId repose et relu : $shortcut" "AppUserModelID $AppUserModelId reapplied and read back: $shortcut")
    }
}

function Test-AnyShortcutToRepair([string]$InstallDir) {
    foreach ($shortcut in Get-ShortcutCandidates) {
        if (Test-ShortcutBelongsToPandia $shortcut $InstallDir) {
            return $true
        }
    }
    return $false
}

function Test-DestinationWritable([string]$Dir, [string]$Label,
        [bool]$AllowMissingDir) {
    # Sonde bornee avant reparation de raccourci : un
    # temporaire unique cree puis supprime exactement
    # dans chaque dossier destination demande (ou son
    # ancetre existant le plus proche si le dossier
    # n'existe pas encore), pour refuser avant
    # modification si OneDrive, une ACL ou l'acces
    # controle aux dossiers (CFA) bloquerait l'ecriture
    # reelle. Echec de creation ou de nettoyage = refus
    # avant modification.
    if (-not $AllowMissingDir -and
            -not (Test-Path -LiteralPath $Dir -PathType Container)) {
        throw (L "Refus : dossier destination absent pour $Label ($Dir). Rien modifie." "Refused: destination folder missing for $Label ($Dir). Nothing changed.")
    }
    $probeDir = $Dir
    while ($probeDir -and
            -not (Test-Path -LiteralPath $probeDir -PathType Container)) {
        $parent = Split-Path -Parent $probeDir
        if (-not $parent -or $parent -ieq $probeDir) { break }
        $probeDir = $parent
    }
    if (-not $probeDir -or
            -not (Test-Path -LiteralPath $probeDir -PathType Container)) {
        throw (L "Refus : dossier destination introuvable pour $Label ($Dir). Rien modifie." "Refused: destination folder not found for $Label ($Dir). Nothing changed.")
    }
    $name = 'PandiaNeuf-probe-' +
        [System.Guid]::NewGuid().ToString('N') + '.tmp'
    $probe = Join-Path $probeDir $name
    $created = $false
    try {
        $stream = [System.IO.File]::Open($probe,
            [System.IO.FileMode]::CreateNew,
            [System.IO.FileAccess]::Write,
            [System.IO.FileShare]::None)
        try {
            $created = $true
            $stream.WriteByte(0)
            $stream.Flush()
        } finally {
            $stream.Dispose()
        }
    } catch {
        if ($created -and
                (Split-Path -Parent $probe) -ieq $probeDir -and
                (Split-Path -Leaf $probe) -eq $name -and
                (Test-Path -LiteralPath $probe -PathType Leaf)) {
            try { Remove-Item -LiteralPath $probe -Force `
                    -ErrorAction Stop } catch { }
        }
        throw (L "Refus : destination non inscriptible pour $Label ($probeDir, OneDrive/ACL/acces controle ?) : $($_.Exception.Message) Rien modifie." "Refused: destination not writable for $Label ($probeDir, OneDrive/ACL/controlled access?): $($_.Exception.Message) Nothing changed.")
    }
    # Nettoyage exact du seul temporaire cree ci-dessus.
    if ((Split-Path -Parent $probe) -ine $probeDir -or
            (Split-Path -Leaf $probe) -ne $name) {
        throw (L "Refus : sonde destination incoherente ($probe). Rien modifie." "Refused: inconsistent destination probe ($probe). Nothing changed.")
    }
    try {
        Remove-Item -LiteralPath $probe -Force -ErrorAction Stop
    } catch {
        throw (L "Refus : temporaire de sonde non nettoye ($probe) : $($_.Exception.Message) Rien modifie." "Refused: probe temporary file not cleaned up ($probe): $($_.Exception.Message) Nothing changed.")
    }
    Write-Host (L "Sonde destination OK : $Label ($probeDir, temporaire unique cree et supprime)." "Destination probe OK: $Label ($probeDir, unique temporary file created and deleted).")
}


function Test-ShortcutRepairDestinations([string]$InstallDir) {
    # Sonde destination avant modification, seulement
    # pour les dossiers des raccourcis reellement a
    # reparer (cible verifiee a nous) : un Bureau/Menu
    # bloque (OneDrive/ACL/acces controle) refuse avant
    # la mise a jour/le rollback, pas apres les copies.
    # Dossier absent refuse (le raccourci a reparer y est,
    # son dossier existe donc ou a disparu entre-temps).
    $probedDirs = @{}
    foreach ($shortcut in Get-ShortcutCandidates) {
        if (-not (Test-ShortcutBelongsToPandia $shortcut `
                $InstallDir)) {
            continue
        }
        $shortcutDir = Split-Path -Parent $shortcut
        if (-not $probedDirs.ContainsKey($shortcutDir)) {
            $probedDirs[$shortcutDir] = $true
            Test-DestinationWritable $shortcutDir `
                (L "raccourci $shortcut" "shortcut $shortcut") $false
        }
    }
}

if ($WhatIfPreference) { $Apply = $false }
$DryRun = -not $Apply

function Write-Step([string]$Message) {
    if ($DryRun) { Write-Host (L "[DRY-RUN] $Message" "[DRY-RUN] $Message") }
    else { Write-Host (L "[APPLY]   $Message" "[APPLY]   $Message") }
}

function Assert-InsideDir([string]$Path, [string]$Dir) {
    $full = [System.IO.Path]::GetFullPath($Path)
    $prefix = [System.IO.Path]::GetFullPath($Dir).TrimEnd('\') + '\'
    if (-not $full.StartsWith($prefix,
            [System.StringComparison]::OrdinalIgnoreCase)) {
        throw (L "Refus : '$full' est hors du dossier PandiaNeuf '$Dir'." "Refused: '$full' is outside the PandiaNeuf folder '$Dir'.")
    }
    return $full
}

function Assert-NotReparsePoint([string]$Path) {
    if (Test-Path -LiteralPath $Path) {
        $item = Get-Item -LiteralPath $Path -Force
        if ($item.Attributes -band
                [System.IO.FileAttributes]::ReparsePoint) {
            throw (L "Refus : '$Path' est un lien (reparse point)." "Refused: '$Path' is a link (reparse point).")
        }
    }
}

function Confirm-Action([string]$Question) {
    if ($Yes) { return $true }
    $answer = Read-Host (L "$Question (oui/non)" "$Question (yes/no)")
    return ($answer.Trim() -match '^(o|oui|y|yes)$')
}

function Get-Sha256([string]$Path) {
    try {
        return (Get-FileHash -LiteralPath $Path -Algorithm SHA256 `
            -ErrorAction Stop).Hash.ToLowerInvariant()
    } catch {
        throw (L "Empreinte illisible pour $Path : $($_.Exception.Message)" "Unreadable fingerprint for ${Path}: $($_.Exception.Message)")
    }
}

# Compare deux versions semver : -1, 0 ou 1. Preversion < release.
function Compare-Version([string]$A, [string]$B) {
    $pattern = '^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?$'
    if ($A -notmatch $pattern) { throw (L "Version invalide : $A" "Invalid version: $A") }
    $aCore = @([int]$Matches[1], [int]$Matches[2], [int]$Matches[3])
    $aPre = $Matches[4]
    if ($B -notmatch $pattern) { throw (L "Version invalide : $B" "Invalid version: $B") }
    $bCore = @([int]$Matches[1], [int]$Matches[2], [int]$Matches[3])
    $bPre = $Matches[4]
    for ($i = 0; $i -lt 3; $i++) {
        if ($aCore[$i] -ne $bCore[$i]) {
            return [Math]::Sign($aCore[$i] - $bCore[$i])
        }
    }
    if (-not $aPre -and -not $bPre) { return 0 }
    if (-not $aPre) { return 1 }
    if (-not $bPre) { return -1 }
    $aIds = $aPre -split '\.'
    $bIds = $bPre -split '\.'
    for ($i = 0; $i -lt [Math]::Max($aIds.Count, $bIds.Count); $i++) {
        if ($i -ge $aIds.Count) { return -1 }
        if ($i -ge $bIds.Count) { return 1 }
        $aNum = 0; $bNum = 0
        $aIsNum = [int]::TryParse($aIds[$i], [ref]$aNum)
        $bIsNum = [int]::TryParse($bIds[$i], [ref]$bNum)
        if ($aIsNum -and $bIsNum) {
            if ($aNum -ne $bNum) { return [Math]::Sign($aNum - $bNum) }
        } elseif ($aIsNum) { return -1 }
        elseif ($bIsNum) { return 1 }
        elseif ($aIds[$i] -cne $bIds[$i]) {
            return [Math]::Sign([string]::CompareOrdinal(
                $aIds[$i], $bIds[$i]))
        }
    }
    return 0
}




function Assert-ExeVersionMatches([string]$Exe, [string]$ExpectedVersion) {
    # Une seule version de verite : celle embarquee dans l'exe
    # (VERSIONINFO depuis CARGO_PKG_VERSION, lue par l'app dans
    # A propos et le declencheur de mise a jour) doit concorder
    # avec la version annoncee du paquet. Sinon manifeste et
    # registre diraient un numero, l'app un autre, et le menu
    # de mise a jour validerait un paquet ensuite refuse.
    $core = ($ExpectedVersion -split '-')[0]
    $fileVersion = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($Exe).FileVersion
    if (-not $fileVersion -or $fileVersion -notmatch '^(\d+\.\d+\.\d+)') {
        throw (L "Version embarquee illisible dans $Exe : paquet refuse, rien modifie." "Unreadable embedded version in ${Exe}: package refused, nothing changed.")
    }
    if ($Matches[1] -ne $core) {
        throw (L "Version du paquet ($ExpectedVersion) differente de la version embarquee dans l'executable ($fileVersion) : paquet refuse, rien modifie." "Package version ($ExpectedVersion) differs from the version embedded in the executable ($fileVersion): package refused, nothing changed.")
    }
}

$UninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\PandiaNeuf'

function Get-ExpectedUninstallCommands([string]$Dir) {
    $powershell = Join-Path $env:SystemRoot `
        'System32\WindowsPowerShell\v1.0\powershell.exe'
    if (-not (Test-Path -LiteralPath $powershell -PathType Leaf)) {
        throw (L "powershell.exe systeme introuvable : $powershell" "System powershell.exe not found: $powershell")
    }
    $script = Join-Path $Dir 'uninstall.ps1'
    $command = '"' + $powershell +
        '" -NoProfile -ExecutionPolicy Bypass -File "' +
        $script + '" -Apply'
    return @($command, "$command -Yes")
}

function Get-RegistryString($Item, [string]$Name) {
    if ($Item.GetValueNames() -notcontains $Name) { return $null }
    if ($Item.GetValueKind($Name) -ne
            [Microsoft.Win32.RegistryValueKind]::String) {
        throw (L "Refus : valeur registre $Name de type inattendu dans l'entree Applications installees PandiaNeuf. Rien modifie." "Refused: registry value $Name has an unexpected type in the PandiaNeuf Installed Apps entry. Nothing changed.")
    }
    return [string]$Item.GetValue($Name)
}

function Assert-UninstallEntryOwnership([string]$Dir) {
    # Ne jamais ecraser une entree qui ne vise pas exactement
    # notre dossier, notre nom et notre commande complete.
    # Une cle vide/incomplete sans identifiant peut etre
    # completee ; tout identifiant present doit concorder.
    if (-not (Test-Path $UninstallKey)) { return }
    $item = Get-Item $UninstallKey
    if (@($item.GetSubKeyNames()).Count -gt 0) {
        throw (L "Refus : l'entree Applications installees PandiaNeuf contient des sous-cles inconnues. Rien modifie." "Refused: the PandiaNeuf Installed Apps entry contains unknown subkeys. Nothing changed.")
    }
    # Restauration complete garantie seulement pour les types
    # connus et sans valeur par defaut : sinon refus avant
    # toute ecriture, jamais une restauration partielle.
    foreach ($valueName in $item.GetValueNames()) {
        if ($valueName -eq '') {
            throw (L "Refus : valeur par defaut presente dans l'entree PandiaNeuf. Rien modifie." "Refused: default value present in the PandiaNeuf entry. Nothing changed.")
        }
        if ($item.GetValueKind($valueName) -notin @(
                [Microsoft.Win32.RegistryValueKind]::String,
                [Microsoft.Win32.RegistryValueKind]::ExpandString,
                [Microsoft.Win32.RegistryValueKind]::Binary,
                [Microsoft.Win32.RegistryValueKind]::DWord,
                [Microsoft.Win32.RegistryValueKind]::MultiString,
                [Microsoft.Win32.RegistryValueKind]::QWord)) {
            throw (L "Refus : type registre non restaurable pour $valueName. Rien modifie." "Refused: registry type cannot be restored for $valueName. Nothing changed.")
        }
    }
    if (@($item.GetValueNames()).Count -eq 0) { return }
    foreach ($required in @('DisplayName', 'InstallLocation',
            'UninstallString', 'QuietUninstallString')) {
        $requiredValue = Get-RegistryString $item $required
        if ([string]::IsNullOrWhiteSpace($requiredValue)) {
            throw (L "Refus : entree Applications installees PandiaNeuf partielle ($required absent ou vide). Rien modifie." "Refused: partial PandiaNeuf Installed Apps entry ($required missing or empty). Nothing changed.")
        }
    }
    $displayName = Get-RegistryString $item 'DisplayName'
    if ($displayName -notin @($AppName, 'Pandia')) {
        throw (L "Refus : l'entree Applications installees PandiaNeuf affiche '$displayName'. Rien modifie." "Refused: the PandiaNeuf Installed Apps entry shows '$displayName'. Nothing changed.")
    }
    $location = Get-RegistryString $item 'InstallLocation'
    if ($true) {
        $normalized = if ([System.IO.Path]::IsPathRooted($location)) {
            [System.IO.Path]::GetFullPath($location).TrimEnd('\')
        } else { '' }
        if ($normalized -ine $Dir.TrimEnd('\')) {
            throw (L "Refus : l'entree Applications installees PandiaNeuf vise '$location', pas '$Dir'. Rien modifie." "Refused: the PandiaNeuf Installed Apps entry points to '$location', not '$Dir'. Nothing changed.")
        }
    }
    $expected = Get-ExpectedUninstallCommands $Dir
    $command = Get-RegistryString $item 'UninstallString'
    if ($command -ine $expected[0]) {
        throw (L "Refus : l'entree Applications installees PandiaNeuf ne contient pas exactement notre commande de desinstallation. Rien modifie." "Refused: the PandiaNeuf Installed Apps entry does not contain exactly our uninstall command. Nothing changed.")
    }
    $quiet = Get-RegistryString $item 'QuietUninstallString'
    if ($quiet -ine $expected[1]) {
        throw (L "Refus : QuietUninstallString de l'entree PandiaNeuf inattendu. Rien modifie." "Refused: unexpected QuietUninstallString in the PandiaNeuf entry. Nothing changed.")
    }
}

function Get-UninstallEntrySnapshot {
    if (-not (Test-Path $UninstallKey)) {
        return @{ Exists = $false; Values = @() }
    }
    $item = Get-Item $UninstallKey
    $values = @()
    foreach ($name in $item.GetValueNames()) {
        $value = $item.GetValue($name, $null,
            [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        if ($value -is [byte[]]) { $value = [byte[]]$value.Clone() }
        if ($value -is [string[]]) { $value = [string[]]$value.Clone() }
        $values += @{ Name = $name; Kind = $item.GetValueKind($name);
                      Value = $value }
    }
    return @{ Exists = $true; Values = $values }
}

function Restore-UninstallEntrySnapshot($Snapshot) {
    if (-not $Snapshot.Exists) {
        if (Test-Path $UninstallKey) {
            Remove-Item -Path $UninstallKey -Recurse -Force `
                -ErrorAction Stop
        }
        return
    }
    New-Item -Path $UninstallKey -Force -ErrorAction Stop | Out-Null
    $item = Get-Item $UninstallKey
    foreach ($name in @($item.GetValueNames())) {
        Remove-ItemProperty -Path $UninstallKey -Name $name `
            -Force -ErrorAction Stop
    }
    foreach ($entry in $Snapshot.Values) {
        $type = switch ($entry.Kind) {
            ([Microsoft.Win32.RegistryValueKind]::String) { 'String' }
            ([Microsoft.Win32.RegistryValueKind]::ExpandString) { 'ExpandString' }
            ([Microsoft.Win32.RegistryValueKind]::Binary) { 'Binary' }
            ([Microsoft.Win32.RegistryValueKind]::DWord) { 'DWord' }
            ([Microsoft.Win32.RegistryValueKind]::MultiString) { 'MultiString' }
            ([Microsoft.Win32.RegistryValueKind]::QWord) { 'QWord' }
            default { throw (L "Type registre non restaurable : $($entry.Kind)" "Registry type cannot be restored: $($entry.Kind)") }
        }
        New-ItemProperty -Path $UninstallKey -Name $entry.Name `
            -Value $entry.Value -PropertyType $type -Force `
            -ErrorAction Stop | Out-Null
    }
}

function Write-UninstallEntry([string]$Dir, [string]$Version,
        [string]$IconLocation, [string[]]$KnownFiles) {
    $uninstallScript = Join-Path $Dir 'uninstall.ps1'
    if (-not (Test-Path -LiteralPath $uninstallScript -PathType Leaf)) {
        throw (L "uninstall.ps1 absent de $Dir : entree Applications installees impossible, operation refusee." "uninstall.ps1 missing from ${Dir}: Installed Apps entry cannot be created, operation refused.")
    }
    Assert-UninstallEntryOwnership $Dir
    $versionParts = $Version.Split('-')[0].Split('.')
    if ($versionParts.Count -ne 3) {
        throw (L "Version invalide pour Applications installees : $Version" "Invalid version for Installed Apps: $Version")
    }
    foreach ($part in $versionParts) {
        $parsed = [int64]0
        if (-not [int64]::TryParse($part, [ref]$parsed) -or
                $parsed -gt [int]::MaxValue) {
            throw (L "Version invalide pour Applications installees : $Version" "Invalid version for Installed Apps: $Version")
        }
    }
    $snapshot = Get-UninstallEntrySnapshot
    try {
        $bytes = [int64]0
        foreach ($name in @($KnownFiles | Select-Object -Unique)) {
            $path = Join-Path $Dir $name
            if (Test-Path -LiteralPath $path -PathType Leaf) {
                $bytes += (Get-Item -LiteralPath $path).Length
            }
        }
        $sizeKb = [int][Math]::Min([int]::MaxValue,
            [Math]::Max(1, [Math]::Ceiling($bytes / 1024.0)))
        $commands = Get-ExpectedUninstallCommands $Dir
        $installDate = $null
        if ($snapshot.Exists) {
            $old = $snapshot.Values |
                Where-Object { $_.Name -eq 'InstallDate' } |
                Select-Object -First 1
            $parsedDate = [datetime]::MinValue
            if ($old -and $old.Kind -eq
                    [Microsoft.Win32.RegistryValueKind]::String -and
                    [datetime]::TryParseExact([string]$old.Value,
                        'yyyyMMdd', $null,
                        [System.Globalization.DateTimeStyles]::None,
                        [ref]$parsedDate) -and
                    $parsedDate -le (Get-Date).Date) {
                $installDate = [string]$old.Value
            }
        }
        if (-not $installDate) {
            $installDate = Get-Date -Format 'yyyyMMdd'
        }
        $parts = $Version.Split('-')[0].Split('.')
        # Le registre HKCU n'offre pas de verrou atomique entre
        # processus du meme utilisateur : reverifier au plus
        # pres de l'ecriture. Ce n'est pas une frontiere de
        # privilege (meme compte, dossier et script modifiables
        # par ce compte), mais aucune entree deja etrangere au
        # moment du controle n'est ecrasee.
        Assert-UninstallEntryOwnership $Dir
        New-Item -Path $UninstallKey -Force -ErrorAction Stop |
            Out-Null
        $values = @{
            DisplayName = $AppName
            DisplayVersion = $Version
            InstallLocation = $Dir
            DisplayIcon = $IconLocation
            UninstallString = $commands[0]
            QuietUninstallString = $commands[1]
            Comments = 'Lecteur multimedia Pandia'
            InstallDate = $installDate
        }
        foreach ($name in $values.Keys) {
            New-ItemProperty -Path $UninstallKey -Name $name `
                -Value $values[$name] -PropertyType String -Force `
                -ErrorAction Stop | Out-Null
        }
        foreach ($entry in @(
                @{ Name = 'EstimatedSize'; Value = $sizeKb },
                @{ Name = 'VersionMajor'; Value = [int]$parts[0] },
                @{ Name = 'VersionMinor'; Value = [int]$parts[1] },
                @{ Name = 'NoModify'; Value = 1 },
                @{ Name = 'NoRepair'; Value = 1 })) {
            New-ItemProperty -Path $UninstallKey -Name $entry.Name `
                -Value $entry.Value -PropertyType DWord -Force `
                -ErrorAction Stop | Out-Null
        }
        foreach ($stale in @('Publisher', 'ModifyPath', 'RepairPath')) {
            if ((Get-Item $UninstallKey).GetValueNames() -contains $stale) {
                Remove-ItemProperty -Path $UninstallKey -Name $stale `
                    -Force -ErrorAction Stop
            }
        }
    } catch {
        $failure = $_.Exception.Message
        try {
            Restore-UninstallEntrySnapshot $snapshot
        } catch {
            throw (L "Entree Applications installees echouee ($failure) ET restauration registre echouee ($($_.Exception.Message))." "Installed Apps entry failed ($failure) AND registry restore failed ($($_.Exception.Message)).")
        }
        throw (L "Entree Applications installees echouee, registre restaure : $failure" "Installed Apps entry failed, registry restored: $failure")
    }
    Write-Host (L "Entree Applications installees synchronisee : $Version, $sizeKb Ko." "Installed Apps entry synchronized: $Version, $sizeKb KB.")
}

function Sync-InstalledAppEntry([string]$Dir, [string]$Version) {
    $iconPath = Join-Path $Dir 'panda.ico'
    if (-not (Test-Path -LiteralPath $iconPath -PathType Leaf)) {
        $iconPath = Join-Path $Dir $ExeName
    }
    Write-UninstallEntry $Dir $Version ('"' + $iconPath + '",0') $KnownFiles
}

function Remove-InstalledAppEntryIfOurs([string]$Dir) {
    if (-not (Test-Path $UninstallKey)) { return }
    Assert-UninstallEntryOwnership $Dir
    Remove-Item -Path $UninstallKey -Recurse -Force -ErrorAction Stop
    Write-Warning (L 'Entree Applications installees retiree : la version restauree ne contient pas uninstall.ps1.' "Installed Apps entry removed: the restored version does not contain uninstall.ps1.")
}

# --- Cle Applications (Jump List sans associations forcees) --
# HKCU\Software\Classes\Applications\PandiaNeuf.exe est
# enregistree par defaut a l'installation (FriendlyAppName,
# DefaultIcon, shell\open\command) SANS SupportedTypes ni
# NoOpenWith quand les associations ne sont pas demandees :
# conditions Microsoft pour que SHAddToRecentDocs enregistre
# automatiquement le type lu pour Pandia, par utilisateur,
# sans UserChoice ni defaut force. Avec -RegisterAssociations,
# SupportedTypes declare tous les types proposes ; un
# SupportedTypes vide ou complet deja present est conserve
# tel quel (aucun type ajoute ni retire, message exact
# selon l'etat relu) par une reinstallation/mise a jour
# sans associations ; un partiel est refuse hors opt-in.
# Propriete stricte, comme l'entree Applications installees :
# toute valeur/sous-cle presente doit etre exactement la
# notre (commande, icone, nom, types connus), sinon refus
# franc AVANT modification, jamais d'ecrasement d'une cle
# etrangere ou partielle incoherente. Les pieces manquantes
# d'une cle par ailleurs a nous sont completees (migration
# des anciennes installations). Snapshot recursif avant
# ecriture, restauration en cas d'echec.

function Assert-ApplicationsSubKeys($Item, [string[]]$Allowed,
        [string]$What) {
    foreach ($name in @($Item.GetSubKeyNames())) {
        if ($name -notin $Allowed) {
            throw (L "Refus : sous-cle inconnue '$name' dans $What (cle Applications PandiaNeuf.exe etrangere ou partielle). Rien modifie." "Refused: unknown subkey '$name' in $What (foreign or partial Applications PandiaNeuf.exe key). Nothing changed.")
        }
    }
}

function Assert-ApplicationsValueNames($Item, [string[]]$Allowed,
        [string]$What) {
    foreach ($name in @($Item.GetValueNames())) {
        if ($name -ieq 'NoOpenWith') {
            throw (L "Refus : NoOpenWith present dans $What : il bloquerait la Jump List, cle laissee intacte. Rien modifie." "Refused: NoOpenWith present in ${What}: it would block the Jump List, key left intact. Nothing changed.")
        }
        if ($name -notin $Allowed) {
            throw (L "Refus : valeur inconnue '$name' dans $What (cle Applications PandiaNeuf.exe etrangere ou partielle). Rien modifie." "Refused: unknown value '$name' in $What (foreign or partial Applications PandiaNeuf.exe key). Nothing changed.")
        }
    }
}

function Assert-ApplicationsValue($Item, [string]$Name,
        [string[]]$AllowedValues, [string]$What) {
    if (@($Item.GetValueNames()) -notcontains $Name) { return }
    if ($Item.GetValueKind($Name) -ne
            [Microsoft.Win32.RegistryValueKind]::String) {
        throw (L "Refus : valeur $Name de type inattendu dans $What. Rien modifie." "Refused: value $Name has an unexpected type in $What. Nothing changed.")
    }
    if ([string]$Item.GetValue($Name) -notin $AllowedValues) {
        throw (L "Refus : valeur $Name inattendue dans $What (cle Applications PandiaNeuf.exe etrangere). Rien modifie." "Refused: unexpected value $Name in $What (foreign Applications PandiaNeuf.exe key). Nothing changed.")
    }
}

function Get-ApplicationsExpectedCommand([string]$Dir) {
    return '"' + (Join-Path $Dir $ExeName) + '" "%1"'
}

function Assert-ApplicationsKeyOwnership([string]$Dir,
        [bool]$WithSupportedTypes) {
    if (-not (Test-Path $ApplicationsKey)) { return }
    $expectedIcons = @(
        ('"' + (Join-Path $Dir 'panda.ico') + '",0'),
        ('"' + (Join-Path $Dir $ExeName) + '",0'))
    $root = Get-Item $ApplicationsKey
    Assert-ApplicationsSubKeys $root `
        @('DefaultIcon', 'shell', 'SupportedTypes') $ApplicationsKey
    Assert-ApplicationsValueNames $root @('FriendlyAppName') `
        $ApplicationsKey
    Assert-ApplicationsValue $root 'FriendlyAppName' @('Pandia') `
        $ApplicationsKey
    if (Test-Path "$ApplicationsKey\DefaultIcon") {
        $icon = Get-Item "$ApplicationsKey\DefaultIcon"
        Assert-ApplicationsSubKeys $icon @() 'DefaultIcon'
        Assert-ApplicationsValueNames $icon @('') 'DefaultIcon'
        Assert-ApplicationsValue $icon '' $expectedIcons 'DefaultIcon'
    }
    if (Test-Path "$ApplicationsKey\shell") {
        $shell = Get-Item "$ApplicationsKey\shell"
        Assert-ApplicationsSubKeys $shell @('open') 'shell'
        Assert-ApplicationsValueNames $shell @() 'shell'
    }
    if (Test-Path "$ApplicationsKey\shell\open") {
        $open = Get-Item "$ApplicationsKey\shell\open"
        Assert-ApplicationsSubKeys $open @('command') 'shell\open'
        Assert-ApplicationsValueNames $open @('FriendlyAppName') `
            'shell\open'
        Assert-ApplicationsValue $open 'FriendlyAppName' `
            @('Pandia') 'shell\open'
    }
    if (Test-Path "$ApplicationsKey\shell\open\command") {
        $command = Get-Item "$ApplicationsKey\shell\open\command"
        Assert-ApplicationsSubKeys $command @() 'shell\open\command'
        Assert-ApplicationsValueNames $command @('') `
            'shell\open\command'
        Assert-ApplicationsValue $command '' `
            @(Get-ApplicationsExpectedCommand $Dir) `
            'shell\open\command'
    }
    if (Test-Path "$ApplicationsKey\SupportedTypes") {
        $types = Get-Item "$ApplicationsKey\SupportedTypes"
        Assert-ApplicationsSubKeys $types @() 'SupportedTypes'
        foreach ($name in @($types.GetValueNames())) {
            if ($name -notin $AssociationExts) {
                throw (L "Refus : type inconnu '$name' dans SupportedTypes (cle Applications PandiaNeuf.exe etrangere). Rien modifie." "Refused: unknown type '$name' in SupportedTypes (foreign Applications PandiaNeuf.exe key). Nothing changed.")
            }
            Assert-ApplicationsValue $types $name @('') `
                'SupportedTypes'
        }
        $count = @($types.GetValueNames()).Count
        if ($count -gt 0 -and $count -ne $AssociationExts.Count -and
                -not $WithSupportedTypes) {
            throw (L "Refus : SupportedTypes partiel ($count types) sans -RegisterAssociations : relancer install.ps1 avec -RegisterAssociations pour le completer, ou retirer la cle a la main. Rien modifie." "Refused: partial SupportedTypes ($count types) without -RegisterAssociations: run install.ps1 again with -RegisterAssociations to complete it, or remove the key manually. Nothing changed.")
        }
    }
}

function Get-RegistryTreeSnapshot([string]$Path) {
    if (-not (Test-Path $Path)) {
        return @{ Exists = $false; Values = @(); Children = @{} }
    }
    $item = Get-Item $Path
    $values = @()
    foreach ($name in @($item.GetValueNames())) {
        $value = $item.GetValue($name, $null,
            [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
        if ($value -is [byte[]]) { $value = [byte[]]$value.Clone() }
        if ($value -is [string[]]) { $value = [string[]]$value.Clone() }
        $values += @{ Name = $name; Kind = $item.GetValueKind($name);
                      Value = $value }
    }
    $children = @{}
    foreach ($name in @($item.GetSubKeyNames())) {
        $children[$name] = Get-RegistryTreeSnapshot "$Path\$name"
    }
    return @{ Exists = $true; Values = $values; Children = $children }
}

function Restore-RegistryTreeSnapshot([string]$Path, $Snapshot) {
    if (-not $Snapshot.Exists) {
        if (Test-Path $Path) {
            Remove-Item -Path $Path -Recurse -Force -ErrorAction Stop
        }
        return
    }
    New-Item -Path $Path -Force -ErrorAction Stop | Out-Null
    $item = Get-Item $Path
    $snapshotNames = @($Snapshot.Values |
        ForEach-Object { $_.Name })
    foreach ($name in @($item.GetValueNames())) {
        if ($name -notin $snapshotNames) {
            if ($name -eq '') {
                $item.DeleteValue('', $false)
            } else {
                Remove-ItemProperty -Path $Path -Name $name `
                    -Force -ErrorAction Stop
            }
        }
    }
    foreach ($entry in $Snapshot.Values) {
        if ($entry.Name -eq '') {
            if ($entry.Kind -ne
                    [Microsoft.Win32.RegistryValueKind]::String) {
                throw (L "Valeur par defaut non restaurable dans $Path : $($entry.Kind)" "Default value cannot be restored in ${Path}: $($entry.Kind)")
            }
            Set-Item -Path $Path -Value $entry.Value `
                -ErrorAction Stop
        } else {
            $type = switch ($entry.Kind) {
                ([Microsoft.Win32.RegistryValueKind]::String) { 'String' }
                ([Microsoft.Win32.RegistryValueKind]::ExpandString) { 'ExpandString' }
                ([Microsoft.Win32.RegistryValueKind]::Binary) { 'Binary' }
                ([Microsoft.Win32.RegistryValueKind]::DWord) { 'DWord' }
                ([Microsoft.Win32.RegistryValueKind]::MultiString) { 'MultiString' }
                ([Microsoft.Win32.RegistryValueKind]::QWord) { 'QWord' }
                default { throw (L "Type registre non restaurable : $($entry.Kind)" "Registry type cannot be restored: $($entry.Kind)") }
            }
            New-ItemProperty -Path $Path -Name $entry.Name `
                -Value $entry.Value -PropertyType $type -Force `
                -ErrorAction Stop | Out-Null
        }
    }
    foreach ($name in @($item.GetSubKeyNames())) {
        if (-not $Snapshot.Children.ContainsKey($name)) {
            Remove-Item -Path "$Path\$name" -Recurse -Force `
                -ErrorAction Stop
        }
    }
    foreach ($name in $Snapshot.Children.Keys) {
        Restore-RegistryTreeSnapshot "$Path\$name" `
            $Snapshot.Children[$name]
    }
}

function Write-ApplicationsRegistration([string]$Dir,
        [string]$IconPath, [bool]$WithSupportedTypes) {
    Assert-ApplicationsKeyOwnership $Dir $WithSupportedTypes
    $snapshot = Get-RegistryTreeSnapshot $ApplicationsKey
    $iconValue = '"' + $IconPath + '",0'
    $commandValue = Get-ApplicationsExpectedCommand $Dir
    try {
        # Reverifier au plus pres de l'ecriture (meme
        # limite que l'entree Applications installees :
        # pas de verrou registre entre processus du meme
        # compte, mais aucune cle deja etrangere au
        # moment du controle n'est ecrasee).
        Assert-ApplicationsKeyOwnership $Dir $WithSupportedTypes
        New-Item -Path "$ApplicationsKey\DefaultIcon" -Force `
            -ErrorAction Stop | Out-Null
        New-Item -Path "$ApplicationsKey\shell\open\command" -Force `
            -ErrorAction Stop | Out-Null
        New-ItemProperty -Path $ApplicationsKey `
            -Name 'FriendlyAppName' -Value 'Pandia' `
            -PropertyType String -Force -ErrorAction Stop | Out-Null
        Set-Item -Path "$ApplicationsKey\DefaultIcon" `
            -Value $iconValue -ErrorAction Stop
        Set-Item -Path "$ApplicationsKey\shell\open\command" `
            -Value $commandValue -ErrorAction Stop
        if ($WithSupportedTypes) {
            New-Item -Path "$ApplicationsKey\SupportedTypes" -Force `
                -ErrorAction Stop | Out-Null
            foreach ($ext in $AssociationExts) {
                New-ItemProperty `
                    -Path "$ApplicationsKey\SupportedTypes" `
                    -Name $ext -Value '' -PropertyType String `
                    -Force -ErrorAction Stop | Out-Null
            }
        }
        # Relecture de controle exacte.
        Assert-ApplicationsKeyOwnership $Dir $WithSupportedTypes
        $root = Get-Item $ApplicationsKey
        if ([string]$root.GetValue('FriendlyAppName') -cne 'Pandia' -or
                [string](Get-Item "$ApplicationsKey\DefaultIcon").GetValue('') -ine $iconValue -or
                [string](Get-Item "$ApplicationsKey\shell\open\command").GetValue('') -ine $commandValue) {
            throw (L 'Relecture de la cle Applications differente de l''ecriture.' "Applications key read back differently from what was written.")
        }
        if ($WithSupportedTypes) {
            $types = Get-Item "$ApplicationsKey\SupportedTypes"
            if (@($types.GetValueNames()).Count -ne
                    $AssociationExts.Count) {
                throw (L 'SupportedTypes relu incomplet.' "SupportedTypes read back incomplete.")
            }
        } elseif (-not $snapshot.Children.ContainsKey(
                'SupportedTypes') -and
                (Test-Path "$ApplicationsKey\SupportedTypes")) {
            throw (L 'SupportedTypes cree sans associations demandees.' "SupportedTypes created without requested associations.")
        }
    } catch {
        $failure = $_.Exception.Message
        try {
            Restore-RegistryTreeSnapshot $ApplicationsKey $snapshot
        } catch {
            throw (L "Cle Applications echouee ($failure) ET restauration registre echouee ($($_.Exception.Message))." "Applications key failed ($failure) AND registry restore failed ($($_.Exception.Message)).")
        }
        throw (L "Cle Applications echouee, registre restaure : $failure" "Applications key failed, registry restored: $failure")
    }
    if ($WithSupportedTypes) {
        Write-Host (L 'Cle Applications synchronisee avec SupportedTypes complet (associations demandees, aucun defaut force).' "Applications key synchronized with complete SupportedTypes (associations requested, no forced default).")
    } elseif ($snapshot.Children.ContainsKey('SupportedTypes')) {
        $priorTypes = @($snapshot.Children['SupportedTypes'].Values).Count
        if ($priorTypes -eq 0) {
            Write-Host (L 'Cle Applications synchronisee, SupportedTypes vide preexistant conserve tel quel (aucun type ajoute ni retire, aucun NoOpenWith, aucun defaut force).' "Applications key synchronized, pre-existing empty SupportedTypes kept as is (no type added or removed, no NoOpenWith, no forced default).")
        } else {
            Write-Host (L "Cle Applications synchronisee, SupportedTypes complet preexistant conserve tel quel ($priorTypes types, aucun ajoute ni retire, aucun NoOpenWith, aucun defaut force)." "Applications key synchronized, pre-existing complete SupportedTypes kept as is ($priorTypes types, none added or removed, no NoOpenWith, no forced default).")
        }
    } else {
        Write-Host (L 'Cle Applications synchronisee sans SupportedTypes ni NoOpenWith (aucun SupportedTypes preexistant : Jump List par enregistrement automatique Microsoft, aucun defaut force).' "Applications key synchronized without SupportedTypes or NoOpenWith (no pre-existing SupportedTypes: Jump List via Microsoft automatic registration, no forced default).")
    }
}

function Sync-ApplicationsRegistration([string]$Dir) {
    # Synchronise le chemin de la cle Applications
    # (migration des anciennes installations sans cle
    # minimale, icone a jour) sans jamais ajouter de
    # SupportedTypes : un SupportedTypes vide ou complet
    # deja enregistre est conserve tel quel, un partiel
    # refuse avant modification
    # (Assert-ApplicationsKeyOwnership, appele aussi en
    # amont de l'operation).
    $iconPath = Join-Path $Dir 'panda.ico'
    if (-not (Test-Path -LiteralPath $iconPath -PathType Leaf)) {
        $iconPath = Join-Path $Dir $ExeName
    }
    Write-ApplicationsRegistration $Dir $iconPath $false
}

function Read-ManifestVersion([string]$InstallDir) {
    $manifest = Join-Path $InstallDir 'install-manifest.txt'
    if (-not (Test-Path -LiteralPath $manifest -PathType Leaf)) {
        throw (L "Manifeste absent ($manifest) : installation introuvable, rien modifie." "Manifest missing ($manifest): installation not found, nothing changed.")
    }
    foreach ($line in Get-Content -LiteralPath $manifest) {
        if ($line -match '^version=(.+)$') {
            return $Matches[1].Trim()
        }
    }
    throw (L "Version absente du manifeste $manifest : rien modifie." "Version missing from manifest ${manifest}: nothing changed.")
}

function Write-Manifest([string]$InstallDir, [string]$Version,
        [string[]]$Files) {
    $manifest = Assert-InsideDir `
        (Join-Path $InstallDir 'install-manifest.txt') $InstallDir
    Assert-NotReparsePoint $manifest
    $lines = @("app=$AppName", "version=$Version",
        "install_dir=$InstallDir") +
        ($Files | ForEach-Object { "file=$_" }) +
        @('file=install-manifest.txt')
    Set-Content -LiteralPath $manifest -Value $lines -Encoding UTF8
}

# Pre-valide une sauvegarde sans rien copier. Renvoie version,
# empreintes et fichiers ; leve si invalide/corrompue.
function Test-Backup([string]$BackupDir, [string]$InstallDir) {
    $backupInfo = Join-Path $BackupDir 'BACKUP.txt'
    if (-not (Test-Path -LiteralPath $backupInfo -PathType Leaf)) {
        throw (L "Sauvegarde invalide : BACKUP.txt absent de $BackupDir. Rien restaure." "Invalid backup: BACKUP.txt missing from $BackupDir. Nothing restored.")
    }
    Assert-NotReparsePoint $backupInfo
    $version = ''
    $hashes = @{}
    foreach ($line in Get-Content -LiteralPath $backupInfo) {
        $line = $line.Trim()
        if ($line -match '^version=(.+)$') { $version = $Matches[1].Trim() }
        elseif ($line -match '^([0-9a-f]{64})  ([A-Za-z0-9._-]+)$') {
            $hashes[$Matches[2]] = $Matches[1]
        }
    }
    if (-not $version -or
            $version -notmatch '^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$') {
        throw (L "Sauvegarde illisible : version invalide dans $backupInfo. Rien restaure." "Unreadable backup: invalid version in $backupInfo. Nothing restored.")
    }
    # Pre-verification complete AVANT la moindre copie : une
    # sauvegarde corrompue ne laisse jamais une installation a
    # moitie restauree.
    $toRestore = @()
    foreach ($name in $KnownFiles) {
        if ($name -eq 'install-manifest.txt') { continue }
        $source = Join-Path $BackupDir $name
        if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
            continue
        }
        Assert-NotReparsePoint $source
        if (-not $hashes.ContainsKey($name)) {
            throw (L "Sauvegarde invalide : empreinte de $name absente de BACKUP.txt. Rien restaure." "Invalid backup: fingerprint of $name missing from BACKUP.txt. Nothing restored.")
        }
        if ((Get-Sha256 $source) -ne $hashes[$name]) {
            throw (L "Sauvegarde corrompue : $name ne correspond pas a BACKUP.txt. Rien restaure." "Corrupted backup: $name does not match BACKUP.txt. Nothing restored.")
        }
        Assert-NotReparsePoint (Join-Path $InstallDir $name)
        $toRestore += $name
    }
    if ($toRestore -notcontains $ExeName -or
            $toRestore -notcontains 'libmpv-2.dll') {
        throw (L "Sauvegarde incomplete : executable ou libmpv-2.dll absent de $BackupDir. Rien restaure." "Incomplete backup: executable or libmpv-2.dll missing from $BackupDir. Nothing restored.")
    }
    Assert-NotReparsePoint (Join-Path $InstallDir 'install-manifest.txt')
    return @{ Version = $version; Hashes = $hashes; Files = $toRestore }
}

# Restaure les fichiers connus d'une sauvegarde pre-validee.
function Restore-Backup([string]$BackupDir, [string]$InstallDir) {
    $checked = Test-Backup $BackupDir $InstallDir
    $version = $checked.Version
    $hashes = $checked.Hashes
    $restored = @()
    foreach ($name in $checked.Files) {
        $dest = Assert-InsideDir (Join-Path $InstallDir $name) $InstallDir
        Copy-Item -LiteralPath (Join-Path $BackupDir $name) `
            -Destination $dest -Force
        if ((Get-Sha256 $dest) -ne $hashes[$name]) {
            throw (L "Restauration verifiee echouee : $name." "Restore verification failed: $name.")
        }
        $restored += $name
    }
    Write-Manifest $InstallDir $version $restored
    if (Test-Path -LiteralPath (Join-Path $InstallDir 'uninstall.ps1') -PathType Leaf) {
        Sync-InstalledAppEntry $InstallDir $version
    } else {
        Remove-InstalledAppEntryIfOurs $InstallDir
    }
    Sync-ApplicationsRegistration $InstallDir
    return $version
}


function Resolve-InstallDir([string]$Requested, [string]$Default,
        [bool]$UseScriptRoot) {
    $candidate = $Requested
    if ([string]::IsNullOrWhiteSpace($candidate) -and $UseScriptRoot -and
            $PSScriptRoot -and
            (Split-Path -Leaf $PSScriptRoot) -ieq 'PandiaNeuf' -and
            (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'install-manifest.txt') -PathType Leaf)) {
        $candidate = $PSScriptRoot
    }
    if ([string]::IsNullOrWhiteSpace($candidate)) {
        $entry = Get-Item -LiteralPath 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\PandiaNeuf' -ErrorAction SilentlyContinue
        if ($entry -and $entry.GetValueNames() -contains 'InstallLocation') {
            $location = [string]$entry.GetValue('InstallLocation')
            if (-not [string]::IsNullOrWhiteSpace($location)) {
                $candidate = $location
            }
        }
    }
    if ([string]::IsNullOrWhiteSpace($candidate)) { $candidate = $Default }
    $candidate = $candidate.Trim().Trim('"').Replace('/', '\')
    if ($candidate.StartsWith('\\')) {
        throw (L 'Refus : dossier reseau interdit, choisir un disque local.' 'Refused: network folder forbidden, choose a local drive.')
    }
    if ($candidate -notmatch '^[A-Za-z]:\\') {
        throw (L "Refus : dossier d'installation absolu attendu, par exemple D:\Applications." "Refused: absolute installation folder expected, for example D:\Applications.")
    }
    if ($candidate -match '[<>"|?*]') {
        throw (L "Refus : dossier d'installation contenant un caractere interdit." "Refused: installation folder contains a forbidden character.")
    }
    $segments = @($candidate.Substring(3).Split('\') |
        Where-Object { $_ -ne '' })
    foreach ($segment in $segments) {
        if ($segment -in @('.', '..') -or $segment.EndsWith('.') -or
                $segment.EndsWith(' ')) {
            throw (L "Refus : nom de dossier Windows invalide '$segment'." "Refused: invalid Windows folder name '$segment'.")
        }
        $stem = ($segment.Split('.')[0]).ToUpperInvariant()
        if ($stem -in @('CON','PRN','AUX','NUL','COM1','COM2','COM3',
                'COM4','COM5','COM6','COM7','COM8','COM9','LPT1','LPT2',
                'LPT3','LPT4','LPT5','LPT6','LPT7','LPT8','LPT9')) {
            throw (L "Refus : nom de dossier reserve par Windows '$segment'." "Refused: folder name reserved by Windows '$segment'.")
        }
    }
    if ($segments.Count -gt 0 -and $segments[0].ToLowerInvariant() -in @(
            'windows','program files','program files (x86)','programdata',
            'system volume information','$recycle.bin','recovery')) {
        throw (L "Refus : dossier systeme interdit, Pandia s'installe pour ton compte sans administrateur." "Refused: system folder forbidden, Pandia installs for your account without administrator rights.")
    }
    if ($segments.Count -eq 0 -or $segments[-1] -ine 'PandiaNeuf') {
        $segments += 'PandiaNeuf'
    } else {
        $segments[-1] = 'PandiaNeuf'
    }
    $full = $candidate.Substring(0,2).ToUpperInvariant() + '\' +
        ($segments -join '\')
    if ($full.Length -gt 240) {
        throw (L "Refus : dossier d'installation trop long." "Refused: installation folder too long.")
    }
    $probe = $full
    while ($probe -and $probe.Length -gt 3) {
        if (Test-Path -LiteralPath $probe) {
            $item = Get-Item -LiteralPath $probe -Force
            if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
                throw (L "Refus : '$probe' est un lien (reparse point)." "Refused: '$probe' is a link (reparse point).")
            }
        }
        $probe = Split-Path -Parent $probe
    }
    $drive = [System.IO.DriveInfo]::new($full.Substring(0, 3))
    if ($drive.DriveType -ne [System.IO.DriveType]::Fixed) {
        throw (L "Refus : disque fixe local requis, lecteur reseau ou amovible refuse." "Refused: fixed local drive required, network or removable drive refused.")
    }
    return [System.IO.Path]::GetFullPath($full)
}


# --- Cibles exactes, rien d'autre ------------------------------------

if ([string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
    throw (L 'LOCALAPPDATA introuvable.' "LOCALAPPDATA not found.")
}
$InstallDir = Resolve-InstallDir $InstallDir `
    (Join-Path $env:LOCALAPPDATA 'Programs\PandiaNeuf') $false
if (-not (Test-Path -LiteralPath $InstallDir -PathType Container)) {
    throw (L "PandiaNeuf non installe ($InstallDir absent) : lancer install.ps1 d'abord. Rien modifie." "PandiaNeuf not installed ($InstallDir missing): run install.ps1 first. Nothing changed.")
}
Assert-NotReparsePoint $InstallDir
Assert-UninstallEntryOwnership $InstallDir
Assert-ApplicationsKeyOwnership $InstallDir $false
# Le script ne se remplace jamais lui-meme pendant son execution :
# lancer la copie du paquet, pas celle installee.
if ($PSCommandPath) {
    $scriptFull = [System.IO.Path]::GetFullPath($PSCommandPath)
    $installPrefix = $InstallDir.TrimEnd('\') + '\'
    if ($scriptFull.StartsWith($installPrefix,
            [System.StringComparison]::OrdinalIgnoreCase)) {
        throw (L "Refus : lancer update.ps1 depuis le paquet, pas depuis le dossier d'installation (il se remplacerait lui-meme). Rien modifie." "Refused: run update.ps1 from the package, not from the installation folder (it would replace itself). Nothing changed.")
    }
}
$installedVersion = ''
try { $installedVersion = Read-ManifestVersion $InstallDir }
catch {
    if (-not $Rollback) { throw }
    Write-Warning (L "Manifeste illisible ($($_.Exception.Message)) : rollback tente quand meme." "Unreadable manifest ($($_.Exception.Message)): rollback attempted anyway.")
}

$running = Get-Process -Name 'PandiaNeuf', 'pandia-neuf' `
        -ErrorAction SilentlyContinue |
    Where-Object {
        try { $_.Path -and $_.Path.StartsWith($InstallDir.TrimEnd('\') + '\',
            [System.StringComparison]::OrdinalIgnoreCase) }
        catch { $false }
    }
if ($running) {
    if ($Apply) {
        throw (L 'PandiaNeuf tourne depuis le dossier d''installation : fermez-le puis relancez. Aucun processus arrete par ce script.' "PandiaNeuf is running from the installation folder: close it, then run again. No process is stopped by this script.")
    }
    Write-Warning (L 'PandiaNeuf tourne depuis le dossier vise : a fermer avant un -Apply.' "PandiaNeuf is running from the target folder: close it before an -Apply.")
}

# --- Rollback manuel ---------------------------------------------------

if ($Rollback) {
    $backups = @(Get-ChildItem -LiteralPath $InstallDir -Directory -Force |
        Where-Object { $_.Name -match '^\.update-backup-(.+)$' -and
            (Test-Path -LiteralPath (Join-Path $_.FullName 'BACKUP.txt') -PathType Leaf) } |
        Sort-Object LastWriteTime -Descending)
    if ($backups.Count -eq 0) {
        throw (L 'Aucune sauvegarde valide .update-backup-* (BACKUP.txt requis) : rollback impossible, rien modifie.' "No valid .update-backup-* backup (BACKUP.txt required): rollback impossible, nothing changed.")
    }
    $backupDir = $null
    foreach ($candidate in $backups) {
        Assert-NotReparsePoint $candidate.FullName
        try {
            $null = Test-Backup $candidate.FullName $InstallDir
            $backupDir = $candidate.FullName
            break
        } catch {
            Write-Warning (L "Sauvegarde ignoree ($($candidate.FullName)) : $($_.Exception.Message)" "Backup skipped ($($candidate.FullName)): $($_.Exception.Message)")
        }
    }
    if (-not $backupDir) {
        throw (L 'Aucune sauvegarde valide : rollback impossible, rien modifie.' "No valid backup: rollback impossible, nothing changed.")
    }
    Write-Host (L "Rollback $AppName (version installee $installedVersion)" "Rollback $AppName (installed version $installedVersion)")
    Write-Step (L "Restaurer la sauvegarde $backupDir (conservee apres restauration)" "Restore backup $backupDir (kept after restore)")
    Write-Step (L "Synchroniser l'entree Applications installees sur la version restauree" "Synchronize the Installed Apps entry to the restored version")
    Write-Step (L "Reposer l'AppUserModelID $AppUserModelId sur les raccourcis Bureau/Menu existants appartenant a Pandia (cible verifiee, jamais recrees ; sonde d'ecriture bornee des dossiers raccourcis et preflight COM avant modification si un raccourci est a reparer)" "Reapply AppUserModelID $AppUserModelId again on existing Desktop/Start shortcuts belonging to Pandia (verified target, never recreated; bounded write probe of shortcut folders and COM preflight before any change if a shortcut needs repair)")
    Write-Step (L "Synchroniser la cle Applications $ApplicationsKey (chemin/icone, sans ajouter de SupportedTypes ni NoOpenWith, aucun defaut force, SupportedTypes vide/complet preexistant conserve tel quel ; cle etrangere/partielle refusee avant modification)" "Synchronize the Applications key $ApplicationsKey (path/icon, without adding SupportedTypes or NoOpenWith, no forced default, pre-existing empty/complete SupportedTypes kept as is; foreign/partial key refused before any change)")
    if ($DryRun) {
        Write-Host (L 'Dry-run termine : rien n''a ete modifie. Relancer avec -Apply -Rollback.' "Dry run finished: nothing was changed. Run again with -Apply -Rollback.")
        return
    }
    if (-not (Confirm-Action (L "Restaurer la sauvegarde $backupDir ?" "Restore backup $backupDir?"))) {
        Write-Host (L 'Annule : rien n''a ete modifie.' "Cancelled: nothing was changed.")
        return
    }
    if (Test-AnyShortcutToRepair $InstallDir) {
        Test-ShortcutRepairDestinations $InstallDir
        Test-ShortcutAppIdPreflight (Join-Path $InstallDir $ExeName)
    }
    $restoredVersion = Restore-Backup $backupDir $InstallDir
    Repair-ShortcutAppUserModelIds $InstallDir
    Write-Host (L "Rollback termine : version $restoredVersion restauree." "Rollback finished: version $restoredVersion restored.")
    if ($Relaunch) {
        Start-Process -FilePath (Join-Path $InstallDir $ExeName) `
            -WorkingDirectory $InstallDir
        Write-Host (L 'PandiaNeuf relance.' "PandiaNeuf relaunched.")
    }
    return
}

# --- Paquet source, verifie avant toute modification -------------------

if (-not $SourceDir) { $SourceDir = $PSScriptRoot }
$SourceDir = [System.IO.Path]::GetFullPath($SourceDir)
Assert-NotReparsePoint $SourceDir
$versionPath = Join-Path $SourceDir 'VERSION.txt'
$sumsPath = Join-Path $SourceDir 'SHA256SUMS.txt'
foreach ($required in @($versionPath, $sumsPath)) {
    if (-not (Test-Path -LiteralPath $required -PathType Leaf)) {
        throw (L "Paquet incomplet : $required absent (paquet package.ps1 attendu). Rien modifie." "Incomplete package: $required missing (package.ps1 package expected). Nothing changed.")
    }
    Assert-NotReparsePoint $required
}
$versionRaw = Get-Content -LiteralPath $versionPath -TotalCount 1
if (-not $versionRaw) {
    throw (L 'VERSION.txt vide : paquet illisible. Rien modifie.' "Empty VERSION.txt: unreadable package. Nothing changed.")
}
$versionLine = $versionRaw.Trim()
if ($versionLine -notmatch '^PandiaNeuf (\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)$') {
    throw (L "VERSION.txt illisible : '$versionLine'. Rien modifie." "Unreadable VERSION.txt: '$versionLine'. Nothing changed.")
}
$newVersion = $Matches[1]
# Version de verite unique : l'exe du paquet doit porter la
# version annoncee, sinon l'app validerait puis ce script
# refuserait apres fermeture de Pandia.
$packageExe = Join-Path $SourceDir $ExeName
if (Test-Path -LiteralPath $packageExe -PathType Leaf) {
    Assert-ExeVersionMatches $packageExe $newVersion
}
if ((Compare-Version $newVersion $installedVersion) -le 0) {
    throw (L "Refus : paquet $newVersion pas plus recent que l'installe $installedVersion (aucun downgrade silencieux). Rien modifie." "Refused: package $newVersion is not newer than installed $installedVersion (no silent downgrade). Nothing changed.")
}

$expectedHashes = @{}
foreach ($rawLine in Get-Content -LiteralPath $sumsPath) {
    $line = $rawLine.Trim()
    if ($line -eq '') { continue }
    if ($line -notmatch '^([0-9a-fA-F]{64})  ([A-Za-z0-9._-]+)$') {
        throw (L "SHA256SUMS.txt malforme, ligne refusee : $line" "Malformed SHA256SUMS.txt, line refused: $line")
    }
    $name = $Matches[2]
    if ($PackageNames -notcontains $name) {
        throw (L "SHA256SUMS.txt : nom hors liste blanche refuse : $name" "SHA256SUMS.txt: name outside the allowlist refused: $name")
    }
    if ($expectedHashes.ContainsKey($name)) {
        throw (L "SHA256SUMS.txt : doublon refuse : $name" "SHA256SUMS.txt: duplicate refused: $name")
    }
    $expectedHashes[$name] = $Matches[1].ToLowerInvariant()
}
foreach ($present in @($CopyNames + 'panda.ico.b64.txt' + 'NOTES-VERSION.txt')) {
    if ((Test-Path -LiteralPath (Join-Path $SourceDir $present) -PathType Leaf) -and
            -not $expectedHashes.ContainsKey($present)) {
        throw (L "Integrite refusee : $present present dans le paquet mais absent de SHA256SUMS.txt. Rien modifie." "Integrity refused: $present is present in the package but missing from SHA256SUMS.txt. Nothing changed.")
    }
}
foreach ($required in @($ExeName, 'libmpv-2.dll', 'uninstall.ps1', 'update.ps1', 'VERSION.txt')) {
    if (-not $expectedHashes.ContainsKey($required)) {
        throw (L "SHA256SUMS.txt incomplet : $required doit y figurer. Rien modifie." "Incomplete SHA256SUMS.txt: $required must be listed. Nothing changed.")
    }
}
foreach ($name in $expectedHashes.Keys) {
    $target = Join-Path $SourceDir $name
    if (-not (Test-Path -LiteralPath $target -PathType Leaf)) {
        throw (L "Paquet incomplet : $name liste mais absent. Rien modifie." "Incomplete package: $name listed but missing. Nothing changed.")
    }
    Assert-NotReparsePoint $target
    if ((Get-Sha256 $target) -ne $expectedHashes[$name]) {
        throw (L "Integrite refusee : $name ne correspond pas a SHA256SUMS.txt (copie corrompue ou modifiee). Rien modifie." "Integrity refused: $name does not match SHA256SUMS.txt (corrupted or modified copy). Nothing changed.")
    }
}

# Marqueur portable du paquet : contenu valide exige, jamais
# copie dans l'installation (profil conserve a la mise a jour).
$portableMarker = Join-Path $SourceDir 'portable.txt'
if (Test-Path -LiteralPath $portableMarker -PathType Leaf) {
    Assert-NotReparsePoint $portableMarker
    $markerLine = Get-Content -LiteralPath $portableMarker -TotalCount 1
    if (-not $markerLine -or $markerLine.Trim() -ine 'Pandia portable') {
        throw (L 'portable.txt invalide : premiere ligne Pandia portable attendue. Rien modifie.' "Invalid portable.txt: first line Pandia portable expected. Nothing changed.")
    }
    if (-not $expectedHashes.ContainsKey('portable.txt')) {
        throw (L 'Integrite refusee : portable.txt present dans le paquet mais absent de SHA256SUMS.txt. Rien modifie.' "Integrity refused: portable.txt is present in the package but missing from SHA256SUMS.txt. Nothing changed.")
    }
}

# Rotation sans ecrasement : apres un rollback, une nouvelle mise
# a jour depuis la meme version reste possible, la sauvegarde
# precedente est conservee sous un suffixe -2, -3, ...
function Get-FreeDir([string]$Base) {
    if (-not (Test-Path -LiteralPath $Base)) { return $Base }
    for ($i = 2; $i -le 99; $i++) {
        $candidate = "$Base-$i"
        if (-not (Test-Path -LiteralPath $candidate)) {
            return $candidate
        }
    }
    throw (L "Refus : trop de dossiers $Base-* conserves. Rien modifie." "Refused: too many kept $Base-* folders. Nothing changed.")
}
$backupDir = Get-FreeDir (Join-Path $InstallDir ".update-backup-$installedVersion")
$stagingDir = Get-FreeDir (Join-Path $InstallDir ".update-staging-$newVersion")

Assert-NotReparsePoint (Join-Path $InstallDir 'install-manifest.txt')
foreach ($name in @($CopyNames + 'panda.ico')) {
    Assert-NotReparsePoint (Join-Path $InstallDir $name)
}
Write-Host (L "Mise a jour $AppName $installedVersion -> $newVersion" "Updating $AppName $installedVersion -> $newVersion")
Write-Host (L "  Paquet : $SourceDir (integrite SHA256 verifiee, pas une signature)" "  Package: $SourceDir (SHA256 integrity verified, not a signature)")
Write-Step (L "Sauvegarder l'installe dans $backupDir" "Back up the installed version to $backupDir")
Write-Step (L "Copier le paquet en staging $stagingDir et reverifier les empreintes" "Copy the package to staging $stagingDir and re-verify fingerprints")
Write-Step (L "Remplacer les fichiers connus dans $InstallDir, verifier, mettre a jour le manifeste" "Replace the known files in $InstallDir, verify, update the manifest")
Write-Step (L "Synchroniser l'entree Applications installees sur $newVersion (version, taille, icone, desinstallation)" "Synchronize the Installed Apps entry to $newVersion (version, size, icon, uninstall)")
Write-Step (L "Reposer l'AppUserModelID $AppUserModelId sur les raccourcis Bureau/Menu existants appartenant a Pandia (cible verifiee, jamais recrees ; sonde d'ecriture bornee des dossiers raccourcis et preflight COM avant modification si un raccourci est a reparer)" "Reapply AppUserModelID $AppUserModelId again on existing Desktop/Start shortcuts belonging to Pandia (verified target, never recreated; bounded write probe of shortcut folders and COM preflight before any change if a shortcut needs repair)")
Write-Step (L "Synchroniser la cle Applications $ApplicationsKey (chemin/icone, sans ajouter de SupportedTypes ni NoOpenWith, aucun defaut force, SupportedTypes vide/complet preexistant conserve tel quel ; cle etrangere/partielle refusee avant modification)" "Synchronize the Applications key $ApplicationsKey (path/icon, without adding SupportedTypes or NoOpenWith, no forced default, pre-existing empty/complete SupportedTypes kept as is; foreign/partial key refused before any change)")
Write-Host (L '  Tout echec apres la sauvegarde declenche un rollback automatique.' "  Any failure after the backup triggers an automatic rollback.")
if ($DryRun) {
    Write-Host (L 'Dry-run termine : rien n''a ete modifie. Relancer avec -Apply.' "Dry run finished: nothing was changed. Run again with -Apply.")
    return
}
if (-not (Confirm-Action (L "Mettre a jour $AppName $installedVersion -> $newVersion ?" "Update $AppName $installedVersion -> $newVersion?"))) {
    Write-Host (L 'Annule : rien n''a ete modifie.' "Cancelled: nothing was changed.")
    return
}

# Preflight COM avant toute modification, seulement si
# un raccourci existant appartenant a Pandia devra
# recevoir l'identite : echec = refus, rien modifie.
if (Test-AnyShortcutToRepair $InstallDir) {
    Test-ShortcutRepairDestinations $InstallDir
    Test-ShortcutAppIdPreflight (Join-Path $InstallDir $ExeName)
}

# --- Application, rollback automatique sur echec ------------------------

$backupDone = $false
try {
    New-Item -ItemType Directory -Path $backupDir | Out-Null
    Assert-NotReparsePoint $backupDir
    $backupLines = @("version=$installedVersion")
    foreach ($name in $KnownFiles) {
        if ($name -eq 'install-manifest.txt') { continue }
        $source = Join-Path $InstallDir $name
        if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
            continue
        }
        Assert-NotReparsePoint $source
        Copy-Item -LiteralPath $source `
            -Destination (Join-Path $backupDir $name)
        $backupLines += "$(Get-Sha256 (Join-Path $backupDir $name))  $name"
    }
    foreach ($required in @($ExeName, 'libmpv-2.dll')) {
        if (-not (Test-Path -LiteralPath (Join-Path $backupDir $required))) {
            throw (L "Sauvegarde incomplete : $required introuvable dans l'installation. Mise a jour refusee avant remplacement." "Incomplete backup: $required not found in the installation. Update refused before replacement.")
        }
    }
    Set-Content -LiteralPath (Join-Path $backupDir 'BACKUP.txt') `
        -Value $backupLines -Encoding ASCII
    $backupDone = $true
    Write-Host (L "Sauvegarde faite : $backupDir" "Backup done: $backupDir")

    New-Item -ItemType Directory -Path $stagingDir | Out-Null
    Assert-NotReparsePoint $stagingDir
    foreach ($name in $CopyNames) {
        $source = Join-Path $SourceDir $name
        if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
            if ($name -in @($ExeName, 'libmpv-2.dll')) {
                throw (L "Paquet incomplet : $name absent." "Incomplete package: $name missing.")
            }
            continue
        }
        Copy-Item -LiteralPath $source `
            -Destination (Join-Path $stagingDir $name)
        if ($expectedHashes.ContainsKey($name) -and
                (Get-Sha256 (Join-Path $stagingDir $name)) -ne
                    $expectedHashes[$name]) {
            throw (L "Staging corrompu : $name ne correspond plus a SHA256SUMS.txt." "Corrupted staging: $name no longer matches SHA256SUMS.txt.")
        }
    }
    # Icone panda : decodee depuis le paquet si presente.
    $iconB64 = Join-Path $SourceDir 'panda.ico.b64.txt'
    if (Test-Path -LiteralPath $iconB64 -PathType Leaf) {
        $payload = (Get-Content -LiteralPath $iconB64 |
            ForEach-Object { $_.Trim() } |
            Where-Object { $_ -ne '' -and -not $_.StartsWith('#') }) -join ''
        $iconBytes = [Convert]::FromBase64String($payload)
        if ($iconBytes.Length -le 6 -or $iconBytes[0] -ne 0 -or
                $iconBytes[1] -ne 0 -or $iconBytes[2] -ne 1 -or
                $iconBytes[3] -ne 0) {
            throw (L 'panda.ico.b64.txt ne decode pas en ICO valide.' "panda.ico.b64.txt does not decode to a valid ICO.")
        }
        [System.IO.File]::WriteAllBytes(
            (Join-Path $stagingDir 'panda.ico'), $iconBytes)
    }

    $installedFiles = @()
    foreach ($name in @($CopyNames + 'panda.ico')) {
        $staged = Join-Path $stagingDir $name
        if (-not (Test-Path -LiteralPath $staged -PathType Leaf)) {
            continue
        }
        $dest = Assert-InsideDir (Join-Path $InstallDir $name) $InstallDir
        Copy-Item -LiteralPath $staged -Destination $dest -Force
        $installedFiles += $name
    }
    foreach ($name in $installedFiles) {
        if ($expectedHashes.ContainsKey($name) -and
                (Get-Sha256 (Join-Path $InstallDir $name)) -ne
                    $expectedHashes[$name]) {
            throw (L "Verification installee echouee : $name." "Installed verification failed: $name.")
        }
    }
    if (Test-Path -LiteralPath (Join-Path $InstallDir 'panda.png')) {
        $installedFiles += 'panda.png'
    }
    Write-Manifest $InstallDir $newVersion $installedFiles
    Sync-InstalledAppEntry $InstallDir $newVersion
    # Migration identite : raccourcis existants a nous
    # seulement, jamais recrees. Echec ici = rollback
    # des fichiers ci-dessous (l'identite deja posee sur
    # un raccourci est inoffensive pour l'ancienne
    # version : meme identifiant stable).
    Repair-ShortcutAppUserModelIds $InstallDir
    Sync-ApplicationsRegistration $InstallDir

    # Nettoyage borne du staging de cette mise a jour seulement.
    # Un echec ici ne rollback pas une mise a jour deja verifiee :
    # le staging restant sera retire par uninstall.ps1.
    try {
        foreach ($name in @($CopyNames + 'panda.ico')) {
            $staged = Join-Path $stagingDir $name
            if (Test-Path -LiteralPath $staged -PathType Leaf) {
                Assert-NotReparsePoint $staged
                Remove-Item -LiteralPath $staged -Force
            }
        }
        if (@(Get-ChildItem -LiteralPath $stagingDir -Force).Count -eq 0) {
            Remove-Item -LiteralPath $stagingDir -Force
        }
    } catch {
        Write-Warning (L "Staging conserve ($stagingDir) : $($_.Exception.Message)" "Staging kept ($stagingDir): $($_.Exception.Message)")
    }
} catch {
    $failure = $_.Exception.Message
    # Nettoyage borne du staging de ce run : un retry ne doit pas
    # etre bloque par les restes d'un echec transitoire.
    try {
        if (Test-Path -LiteralPath $stagingDir -PathType Container) {
            foreach ($name in @($CopyNames + 'panda.ico')) {
                $staged = Join-Path $stagingDir $name
                if (Test-Path -LiteralPath $staged -PathType Leaf) {
                    Assert-NotReparsePoint $staged
                    Remove-Item -LiteralPath $staged -Force
                }
            }
            if (@(Get-ChildItem -LiteralPath $stagingDir -Force).Count -eq 0) {
                Remove-Item -LiteralPath $stagingDir -Force
            }
        }
    } catch {
        Write-Warning (L "Staging conserve ($stagingDir) : $($_.Exception.Message)" "Staging kept ($stagingDir): $($_.Exception.Message)")
    }
    if ($backupDone) {
        $rollbackDone = $false
        try {
            $restored = Restore-Backup $backupDir $InstallDir
            $rollbackDone = $true
            throw (L "Mise a jour echouee ($failure). Rollback automatique fait : version $restored restauree, sauvegarde conservee dans $backupDir." "Update failed ($failure). Automatic rollback done: version $restored restored, backup kept in $backupDir.")
        } catch {
            if ($rollbackDone) { throw }
            throw (L "Mise a jour echouee ($failure) ET rollback echoue ($($_.Exception.Message)). Sauvegarde conservee dans $backupDir : restaurer avec -Apply -Rollback." "Update failed ($failure) AND rollback failed ($($_.Exception.Message)). Backup kept in ${backupDir}: restore with -Apply -Rollback.")
        }
    }
    throw (L "Mise a jour echouee avant sauvegarde : $failure" "Update failed before backup: $failure")
}

Write-Host (L "Mise a jour terminee : $AppName $newVersion (sauvegarde $installedVersion dans $backupDir)." "Update finished: $AppName $newVersion (backup of $installedVersion in $backupDir).")
if ($Relaunch) {
    Start-Process -FilePath (Join-Path $InstallDir $ExeName) `
        -WorkingDirectory $InstallDir
    Write-Host (L 'PandiaNeuf relance.' "PandiaNeuf relaunched.")
}
