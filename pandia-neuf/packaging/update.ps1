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
    [switch]$Relaunch
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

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
                    "AppUserModelID relu different de celui demande sur " + path);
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
        throw "Preflight raccourcis (COM/AppUserModelID) echoue avant toute modification, operation refusee : $($_.Exception.Message)"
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
            Write-Warning "Preflight : temporaire conserve ($dir) : $($_.Exception.Message)"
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
            Write-Warning "Raccourci intouche (lien, cible relative/illisible ou etrangere a Pandia installe) : $shortcut"
            continue
        }
        Initialize-ShortcutAppIdHelper
        [PandiaNeufShell.ShortcutAppId]::Set(
            $shortcut, $AppUserModelId)
        Write-Host "AppUserModelID $AppUserModelId repose et relu : $shortcut"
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
        throw "Refus : dossier destination absent pour $Label ($Dir). Rien modifie."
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
        throw "Refus : dossier destination introuvable pour $Label ($Dir). Rien modifie."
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
        throw "Refus : destination non inscriptible pour $Label ($probeDir, OneDrive/ACL/acces controle ?) : $($_.Exception.Message) Rien modifie."
    }
    # Nettoyage exact du seul temporaire cree ci-dessus.
    if ((Split-Path -Parent $probe) -ine $probeDir -or
            (Split-Path -Leaf $probe) -ne $name) {
        throw "Refus : sonde destination incoherente ($probe). Rien modifie."
    }
    try {
        Remove-Item -LiteralPath $probe -Force -ErrorAction Stop
    } catch {
        throw "Refus : temporaire de sonde non nettoye ($probe) : $($_.Exception.Message) Rien modifie."
    }
    Write-Host "Sonde destination OK : $Label ($probeDir, temporaire unique cree et supprime)."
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
                "raccourci $shortcut" $false
        }
    }
}

if ($WhatIfPreference) { $Apply = $false }
$DryRun = -not $Apply

function Write-Step([string]$Message) {
    if ($DryRun) { Write-Host "[DRY-RUN] $Message" }
    else { Write-Host "[APPLY]   $Message" }
}

function Assert-InsideDir([string]$Path, [string]$Dir) {
    $full = [System.IO.Path]::GetFullPath($Path)
    $prefix = [System.IO.Path]::GetFullPath($Dir).TrimEnd('\') + '\'
    if (-not $full.StartsWith($prefix,
            [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Refus : '$full' est hors du dossier PandiaNeuf '$Dir'."
    }
    return $full
}

function Assert-NotReparsePoint([string]$Path) {
    if (Test-Path -LiteralPath $Path) {
        $item = Get-Item -LiteralPath $Path -Force
        if ($item.Attributes -band
                [System.IO.FileAttributes]::ReparsePoint) {
            throw "Refus : '$Path' est un lien (reparse point)."
        }
    }
}

function Confirm-Action([string]$Question) {
    if ($Yes) { return $true }
    $answer = Read-Host "$Question (oui/non)"
    return ($answer -match '^(o|oui|y|yes)$')
}

function Get-Sha256([string]$Path) {
    try {
        return (Get-FileHash -LiteralPath $Path -Algorithm SHA256 `
            -ErrorAction Stop).Hash.ToLowerInvariant()
    } catch {
        throw "Empreinte illisible pour $Path : $($_.Exception.Message)"
    }
}

# Compare deux versions semver : -1, 0 ou 1. Preversion < release.
function Compare-Version([string]$A, [string]$B) {
    $pattern = '^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?$'
    if ($A -notmatch $pattern) { throw "Version invalide : $A" }
    $aCore = @([int]$Matches[1], [int]$Matches[2], [int]$Matches[3])
    $aPre = $Matches[4]
    if ($B -notmatch $pattern) { throw "Version invalide : $B" }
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
        throw "Version embarquee illisible dans $Exe : paquet refuse, rien modifie."
    }
    if ($Matches[1] -ne $core) {
        throw "Version du paquet ($ExpectedVersion) differente de la version embarquee dans l'executable ($fileVersion) : paquet refuse, rien modifie."
    }
}

$UninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\PandiaNeuf'

function Get-ExpectedUninstallCommands([string]$Dir) {
    $powershell = Join-Path $env:SystemRoot `
        'System32\WindowsPowerShell\v1.0\powershell.exe'
    if (-not (Test-Path -LiteralPath $powershell -PathType Leaf)) {
        throw "powershell.exe systeme introuvable : $powershell"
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
        throw "Refus : valeur registre $Name de type inattendu dans l'entree Applications installees PandiaNeuf. Rien modifie."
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
        throw "Refus : l'entree Applications installees PandiaNeuf contient des sous-cles inconnues. Rien modifie."
    }
    # Restauration complete garantie seulement pour les types
    # connus et sans valeur par defaut : sinon refus avant
    # toute ecriture, jamais une restauration partielle.
    foreach ($valueName in $item.GetValueNames()) {
        if ($valueName -eq '') {
            throw "Refus : valeur par defaut presente dans l'entree PandiaNeuf. Rien modifie."
        }
        if ($item.GetValueKind($valueName) -notin @(
                [Microsoft.Win32.RegistryValueKind]::String,
                [Microsoft.Win32.RegistryValueKind]::ExpandString,
                [Microsoft.Win32.RegistryValueKind]::Binary,
                [Microsoft.Win32.RegistryValueKind]::DWord,
                [Microsoft.Win32.RegistryValueKind]::MultiString,
                [Microsoft.Win32.RegistryValueKind]::QWord)) {
            throw "Refus : type registre non restaurable pour $valueName. Rien modifie."
        }
    }
    if (@($item.GetValueNames()).Count -eq 0) { return }
    foreach ($required in @('DisplayName', 'InstallLocation',
            'UninstallString', 'QuietUninstallString')) {
        $requiredValue = Get-RegistryString $item $required
        if ([string]::IsNullOrWhiteSpace($requiredValue)) {
            throw "Refus : entree Applications installees PandiaNeuf partielle ($required absent ou vide). Rien modifie."
        }
    }
    $displayName = Get-RegistryString $item 'DisplayName'
    if ($displayName -notin @($AppName, 'Pandia')) {
        throw "Refus : l'entree Applications installees PandiaNeuf affiche '$displayName'. Rien modifie."
    }
    $location = Get-RegistryString $item 'InstallLocation'
    if ($true) {
        $normalized = if ([System.IO.Path]::IsPathRooted($location)) {
            [System.IO.Path]::GetFullPath($location).TrimEnd('\')
        } else { '' }
        if ($normalized -ine $Dir.TrimEnd('\')) {
            throw "Refus : l'entree Applications installees PandiaNeuf vise '$location', pas '$Dir'. Rien modifie."
        }
    }
    $expected = Get-ExpectedUninstallCommands $Dir
    $command = Get-RegistryString $item 'UninstallString'
    if ($command -ine $expected[0]) {
        throw "Refus : l'entree Applications installees PandiaNeuf ne contient pas exactement notre commande de desinstallation. Rien modifie."
    }
    $quiet = Get-RegistryString $item 'QuietUninstallString'
    if ($quiet -ine $expected[1]) {
        throw "Refus : QuietUninstallString de l'entree PandiaNeuf inattendu. Rien modifie."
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
            default { throw "Type registre non restaurable : $($entry.Kind)" }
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
        throw "uninstall.ps1 absent de $Dir : entree Applications installees impossible, operation refusee."
    }
    Assert-UninstallEntryOwnership $Dir
    $versionParts = $Version.Split('-')[0].Split('.')
    if ($versionParts.Count -ne 3) {
        throw "Version invalide pour Applications installees : $Version"
    }
    foreach ($part in $versionParts) {
        $parsed = [int64]0
        if (-not [int64]::TryParse($part, [ref]$parsed) -or
                $parsed -gt [int]::MaxValue) {
            throw "Version invalide pour Applications installees : $Version"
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
            throw "Entree Applications installees echouee ($failure) ET restauration registre echouee ($($_.Exception.Message))."
        }
        throw "Entree Applications installees echouee, registre restaure : $failure"
    }
    Write-Host "Entree Applications installees synchronisee : $Version, $sizeKb Ko."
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
    Write-Warning 'Entree Applications installees retiree : la version restauree ne contient pas uninstall.ps1.'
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
            throw "Refus : sous-cle inconnue '$name' dans $What (cle Applications PandiaNeuf.exe etrangere ou partielle). Rien modifie."
        }
    }
}

function Assert-ApplicationsValueNames($Item, [string[]]$Allowed,
        [string]$What) {
    foreach ($name in @($Item.GetValueNames())) {
        if ($name -ieq 'NoOpenWith') {
            throw "Refus : NoOpenWith present dans $What : il bloquerait la Jump List, cle laissee intacte. Rien modifie."
        }
        if ($name -notin $Allowed) {
            throw "Refus : valeur inconnue '$name' dans $What (cle Applications PandiaNeuf.exe etrangere ou partielle). Rien modifie."
        }
    }
}

function Assert-ApplicationsValue($Item, [string]$Name,
        [string[]]$AllowedValues, [string]$What) {
    if (@($Item.GetValueNames()) -notcontains $Name) { return }
    if ($Item.GetValueKind($Name) -ne
            [Microsoft.Win32.RegistryValueKind]::String) {
        throw "Refus : valeur $Name de type inattendu dans $What. Rien modifie."
    }
    if ([string]$Item.GetValue($Name) -notin $AllowedValues) {
        throw "Refus : valeur $Name inattendue dans $What (cle Applications PandiaNeuf.exe etrangere). Rien modifie."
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
                throw "Refus : type inconnu '$name' dans SupportedTypes (cle Applications PandiaNeuf.exe etrangere). Rien modifie."
            }
            Assert-ApplicationsValue $types $name @('') `
                'SupportedTypes'
        }
        $count = @($types.GetValueNames()).Count
        if ($count -gt 0 -and $count -ne $AssociationExts.Count -and
                -not $WithSupportedTypes) {
            throw "Refus : SupportedTypes partiel ($count types) sans -RegisterAssociations : relancer install.ps1 avec -RegisterAssociations pour le completer, ou retirer la cle a la main. Rien modifie."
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
                throw "Valeur par defaut non restaurable dans $Path : $($entry.Kind)"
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
                default { throw "Type registre non restaurable : $($entry.Kind)" }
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
            throw 'Relecture de la cle Applications differente de l''ecriture.'
        }
        if ($WithSupportedTypes) {
            $types = Get-Item "$ApplicationsKey\SupportedTypes"
            if (@($types.GetValueNames()).Count -ne
                    $AssociationExts.Count) {
                throw 'SupportedTypes relu incomplet.'
            }
        } elseif (-not $snapshot.Children.ContainsKey(
                'SupportedTypes') -and
                (Test-Path "$ApplicationsKey\SupportedTypes")) {
            throw 'SupportedTypes cree sans associations demandees.'
        }
    } catch {
        $failure = $_.Exception.Message
        try {
            Restore-RegistryTreeSnapshot $ApplicationsKey $snapshot
        } catch {
            throw "Cle Applications echouee ($failure) ET restauration registre echouee ($($_.Exception.Message))."
        }
        throw "Cle Applications echouee, registre restaure : $failure"
    }
    if ($WithSupportedTypes) {
        Write-Host 'Cle Applications synchronisee avec SupportedTypes complet (associations demandees, aucun defaut force).'
    } elseif ($snapshot.Children.ContainsKey('SupportedTypes')) {
        $priorTypes = @($snapshot.Children['SupportedTypes'].Values).Count
        if ($priorTypes -eq 0) {
            Write-Host 'Cle Applications synchronisee, SupportedTypes vide preexistant conserve tel quel (aucun type ajoute ni retire, aucun NoOpenWith, aucun defaut force).'
        } else {
            Write-Host "Cle Applications synchronisee, SupportedTypes complet preexistant conserve tel quel ($priorTypes types, aucun ajoute ni retire, aucun NoOpenWith, aucun defaut force)."
        }
    } else {
        Write-Host 'Cle Applications synchronisee sans SupportedTypes ni NoOpenWith (aucun SupportedTypes preexistant : Jump List par enregistrement automatique Microsoft, aucun defaut force).'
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
        throw "Manifeste absent ($manifest) : installation introuvable, rien modifie."
    }
    foreach ($line in Get-Content -LiteralPath $manifest) {
        if ($line -match '^version=(.+)$') {
            return $Matches[1].Trim()
        }
    }
    throw "Version absente du manifeste $manifest : rien modifie."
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
    Set-Content -LiteralPath $manifest -Value $lines -Encoding ASCII
}

# Pre-valide une sauvegarde sans rien copier. Renvoie version,
# empreintes et fichiers ; leve si invalide/corrompue.
function Test-Backup([string]$BackupDir, [string]$InstallDir) {
    $backupInfo = Join-Path $BackupDir 'BACKUP.txt'
    if (-not (Test-Path -LiteralPath $backupInfo -PathType Leaf)) {
        throw "Sauvegarde invalide : BACKUP.txt absent de $BackupDir. Rien restaure."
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
        throw "Sauvegarde illisible : version invalide dans $backupInfo. Rien restaure."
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
            throw "Sauvegarde invalide : empreinte de $name absente de BACKUP.txt. Rien restaure."
        }
        if ((Get-Sha256 $source) -ne $hashes[$name]) {
            throw "Sauvegarde corrompue : $name ne correspond pas a BACKUP.txt. Rien restaure."
        }
        Assert-NotReparsePoint (Join-Path $InstallDir $name)
        $toRestore += $name
    }
    if ($toRestore -notcontains $ExeName -or
            $toRestore -notcontains 'libmpv-2.dll') {
        throw "Sauvegarde incomplete : executable ou libmpv-2.dll absent de $BackupDir. Rien restaure."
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
            throw "Restauration verifiee echouee : $name."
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

# --- Cibles exactes, rien d'autre ------------------------------------

if ([string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
    throw 'LOCALAPPDATA introuvable.'
}
$expected = Join-Path $env:LOCALAPPDATA 'Programs\PandiaNeuf'
$InstallDir = [System.IO.Path]::GetFullPath($expected)
if (-not (Test-Path -LiteralPath $InstallDir -PathType Container)) {
    throw "PandiaNeuf non installe ($InstallDir absent) : lancer install.ps1 d'abord. Rien modifie."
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
        throw "Refus : lancer update.ps1 depuis le paquet, pas depuis le dossier d'installation (il se remplacerait lui-meme). Rien modifie."
    }
}
$installedVersion = ''
try { $installedVersion = Read-ManifestVersion $InstallDir }
catch {
    if (-not $Rollback) { throw }
    Write-Warning "Manifeste illisible ($($_.Exception.Message)) : rollback tente quand meme."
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
        throw 'PandiaNeuf tourne depuis le dossier d''installation : fermez-le puis relancez. Aucun processus arrete par ce script.'
    }
    Write-Warning 'PandiaNeuf tourne depuis le dossier vise : a fermer avant un -Apply.'
}

# --- Rollback manuel ---------------------------------------------------

if ($Rollback) {
    $backups = @(Get-ChildItem -LiteralPath $InstallDir -Directory -Force |
        Where-Object { $_.Name -match '^\.update-backup-(.+)$' -and
            (Test-Path -LiteralPath (Join-Path $_.FullName 'BACKUP.txt') -PathType Leaf) } |
        Sort-Object LastWriteTime -Descending)
    if ($backups.Count -eq 0) {
        throw 'Aucune sauvegarde valide .update-backup-* (BACKUP.txt requis) : rollback impossible, rien modifie.'
    }
    $backupDir = $null
    foreach ($candidate in $backups) {
        Assert-NotReparsePoint $candidate.FullName
        try {
            $null = Test-Backup $candidate.FullName $InstallDir
            $backupDir = $candidate.FullName
            break
        } catch {
            Write-Warning "Sauvegarde ignoree ($($candidate.FullName)) : $($_.Exception.Message)"
        }
    }
    if (-not $backupDir) {
        throw 'Aucune sauvegarde valide : rollback impossible, rien modifie.'
    }
    Write-Host "Rollback $AppName (version installee $installedVersion)"
    Write-Step "Restaurer la sauvegarde $backupDir (conservee apres restauration)"
    Write-Step "Synchroniser l'entree Applications installees sur la version restauree"
    Write-Step "Reposer l'AppUserModelID $AppUserModelId sur les raccourcis Bureau/Menu existants appartenant a Pandia (cible verifiee, jamais recrees ; sonde d'ecriture bornee des dossiers raccourcis et preflight COM avant modification si un raccourci est a reparer)"
    Write-Step "Synchroniser la cle Applications $ApplicationsKey (chemin/icone, sans ajouter de SupportedTypes ni NoOpenWith, aucun defaut force, SupportedTypes vide/complet preexistant conserve tel quel ; cle etrangere/partielle refusee avant modification)"
    if ($DryRun) {
        Write-Host 'Dry-run termine : rien n''a ete modifie. Relancer avec -Apply -Rollback.'
        return
    }
    if (-not (Confirm-Action "Restaurer la sauvegarde $backupDir ?")) {
        Write-Host 'Annule : rien n''a ete modifie.'
        return
    }
    if (Test-AnyShortcutToRepair $InstallDir) {
        Test-ShortcutRepairDestinations $InstallDir
        Test-ShortcutAppIdPreflight (Join-Path $InstallDir $ExeName)
    }
    $restoredVersion = Restore-Backup $backupDir $InstallDir
    Repair-ShortcutAppUserModelIds $InstallDir
    Write-Host "Rollback termine : version $restoredVersion restauree."
    if ($Relaunch) {
        Start-Process -FilePath (Join-Path $InstallDir $ExeName) `
            -WorkingDirectory $InstallDir
        Write-Host 'PandiaNeuf relance.'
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
        throw "Paquet incomplet : $required absent (paquet package.ps1 attendu). Rien modifie."
    }
    Assert-NotReparsePoint $required
}
$versionRaw = Get-Content -LiteralPath $versionPath -TotalCount 1
if (-not $versionRaw) {
    throw 'VERSION.txt vide : paquet illisible. Rien modifie.'
}
$versionLine = $versionRaw.Trim()
if ($versionLine -notmatch '^PandiaNeuf (\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)$') {
    throw "VERSION.txt illisible : '$versionLine'. Rien modifie."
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
    throw "Refus : paquet $newVersion pas plus recent que l'installe $installedVersion (aucun downgrade silencieux). Rien modifie."
}

$expectedHashes = @{}
foreach ($rawLine in Get-Content -LiteralPath $sumsPath) {
    $line = $rawLine.Trim()
    if ($line -eq '') { continue }
    if ($line -notmatch '^([0-9a-fA-F]{64})  ([A-Za-z0-9._-]+)$') {
        throw "SHA256SUMS.txt malforme, ligne refusee : $line"
    }
    $name = $Matches[2]
    if ($PackageNames -notcontains $name) {
        throw "SHA256SUMS.txt : nom hors liste blanche refuse : $name"
    }
    if ($expectedHashes.ContainsKey($name)) {
        throw "SHA256SUMS.txt : doublon refuse : $name"
    }
    $expectedHashes[$name] = $Matches[1].ToLowerInvariant()
}
foreach ($present in @($CopyNames + 'panda.ico.b64.txt' + 'NOTES-VERSION.txt')) {
    if ((Test-Path -LiteralPath (Join-Path $SourceDir $present) -PathType Leaf) -and
            -not $expectedHashes.ContainsKey($present)) {
        throw "Integrite refusee : $present present dans le paquet mais absent de SHA256SUMS.txt. Rien modifie."
    }
}
foreach ($required in @($ExeName, 'libmpv-2.dll', 'uninstall.ps1', 'update.ps1', 'VERSION.txt')) {
    if (-not $expectedHashes.ContainsKey($required)) {
        throw "SHA256SUMS.txt incomplet : $required doit y figurer. Rien modifie."
    }
}
foreach ($name in $expectedHashes.Keys) {
    $target = Join-Path $SourceDir $name
    if (-not (Test-Path -LiteralPath $target -PathType Leaf)) {
        throw "Paquet incomplet : $name liste mais absent. Rien modifie."
    }
    Assert-NotReparsePoint $target
    if ((Get-Sha256 $target) -ne $expectedHashes[$name]) {
        throw "Integrite refusee : $name ne correspond pas a SHA256SUMS.txt (copie corrompue ou modifiee). Rien modifie."
    }
}

# Marqueur portable du paquet : contenu valide exige, jamais
# copie dans l'installation (profil conserve a la mise a jour).
$portableMarker = Join-Path $SourceDir 'portable.txt'
if (Test-Path -LiteralPath $portableMarker -PathType Leaf) {
    Assert-NotReparsePoint $portableMarker
    $markerLine = Get-Content -LiteralPath $portableMarker -TotalCount 1
    if (-not $markerLine -or $markerLine.Trim() -ine 'Pandia portable') {
        throw 'portable.txt invalide : premiere ligne Pandia portable attendue. Rien modifie.'
    }
    if (-not $expectedHashes.ContainsKey('portable.txt')) {
        throw 'Integrite refusee : portable.txt present dans le paquet mais absent de SHA256SUMS.txt. Rien modifie.'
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
    throw "Refus : trop de dossiers $Base-* conserves. Rien modifie."
}
$backupDir = Get-FreeDir (Join-Path $InstallDir ".update-backup-$installedVersion")
$stagingDir = Get-FreeDir (Join-Path $InstallDir ".update-staging-$newVersion")

Assert-NotReparsePoint (Join-Path $InstallDir 'install-manifest.txt')
foreach ($name in @($CopyNames + 'panda.ico')) {
    Assert-NotReparsePoint (Join-Path $InstallDir $name)
}
Write-Host "Mise a jour $AppName $installedVersion -> $newVersion"
Write-Host "  Paquet : $SourceDir (integrite SHA256 verifiee, pas une signature)"
Write-Step "Sauvegarder l'installe dans $backupDir"
Write-Step "Copier le paquet en staging $stagingDir et reverifier les empreintes"
Write-Step "Remplacer les fichiers connus dans $InstallDir, verifier, mettre a jour le manifeste"
Write-Step "Synchroniser l'entree Applications installees sur $newVersion (version, taille, icone, desinstallation)"
Write-Step "Reposer l'AppUserModelID $AppUserModelId sur les raccourcis Bureau/Menu existants appartenant a Pandia (cible verifiee, jamais recrees ; sonde d'ecriture bornee des dossiers raccourcis et preflight COM avant modification si un raccourci est a reparer)"
Write-Step "Synchroniser la cle Applications $ApplicationsKey (chemin/icone, sans ajouter de SupportedTypes ni NoOpenWith, aucun defaut force, SupportedTypes vide/complet preexistant conserve tel quel ; cle etrangere/partielle refusee avant modification)"
Write-Host '  Tout echec apres la sauvegarde declenche un rollback automatique.'
if ($DryRun) {
    Write-Host 'Dry-run termine : rien n''a ete modifie. Relancer avec -Apply.'
    return
}
if (-not (Confirm-Action "Mettre a jour $AppName $installedVersion -> $newVersion ?")) {
    Write-Host 'Annule : rien n''a ete modifie.'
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
            throw "Sauvegarde incomplete : $required introuvable dans l'installation. Mise a jour refusee avant remplacement."
        }
    }
    Set-Content -LiteralPath (Join-Path $backupDir 'BACKUP.txt') `
        -Value $backupLines -Encoding ASCII
    $backupDone = $true
    Write-Host "Sauvegarde faite : $backupDir"

    New-Item -ItemType Directory -Path $stagingDir | Out-Null
    Assert-NotReparsePoint $stagingDir
    foreach ($name in $CopyNames) {
        $source = Join-Path $SourceDir $name
        if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {
            if ($name -in @($ExeName, 'libmpv-2.dll')) {
                throw "Paquet incomplet : $name absent."
            }
            continue
        }
        Copy-Item -LiteralPath $source `
            -Destination (Join-Path $stagingDir $name)
        if ($expectedHashes.ContainsKey($name) -and
                (Get-Sha256 (Join-Path $stagingDir $name)) -ne
                    $expectedHashes[$name]) {
            throw "Staging corrompu : $name ne correspond plus a SHA256SUMS.txt."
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
            throw 'panda.ico.b64.txt ne decode pas en ICO valide.'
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
            throw "Verification installee echouee : $name."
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
        Write-Warning "Staging conserve ($stagingDir) : $($_.Exception.Message)"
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
        Write-Warning "Staging conserve ($stagingDir) : $($_.Exception.Message)"
    }
    if ($backupDone) {
        try {
            $restored = Restore-Backup $backupDir $InstallDir
            throw "Mise a jour echouee ($failure) Rollback automatique fait : version $restored restauree, sauvegarde conservee dans $backupDir."
        } catch {
            if ($_.Exception.Message -like 'Mise a jour echouee*') { throw }
            throw "Mise a jour echouee ($failure) ET rollback echoue ($($_.Exception.Message)) Sauvegarde conservee dans $backupDir : restaurer avec -Apply -Rollback."
        }
    }
    throw
}

Write-Host "Mise a jour terminee : $AppName $newVersion (sauvegarde $installedVersion dans $backupDir)."
if ($Relaunch) {
    Start-Process -FilePath (Join-Path $InstallDir $ExeName) `
        -WorkingDirectory $InstallDir
    Write-Host 'PandiaNeuf relance.'
}
