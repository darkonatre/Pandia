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
    'uninstall.ps1', 'update.ps1', 'LICENCES.txt',
    'install-manifest.txt')
# Fichiers pouvant figurer dans SHA256SUMS.txt d'un paquet.
$PackageNames = @($ExeName, 'libmpv-2.dll', 'install.ps1',
    'uninstall.ps1', 'update.ps1', 'LICENCES.txt',
    'panda.ico.b64.txt', 'README.md', 'VERSION.txt',
    'portable.txt')
# Fichiers du paquet copies dans l'installation.
$CopyNames = @($ExeName, 'libmpv-2.dll', 'uninstall.ps1',
    'update.ps1', 'LICENCES.txt')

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
    if ($DryRun) {
        Write-Host 'Dry-run termine : rien n''a ete modifie. Relancer avec -Apply -Rollback.'
        return
    }
    if (-not (Confirm-Action "Restaurer la sauvegarde $backupDir ?")) {
        Write-Host 'Annule : rien n''a ete modifie.'
        return
    }
    $restoredVersion = Restore-Backup $backupDir $InstallDir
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
foreach ($present in @($CopyNames + 'panda.ico.b64.txt')) {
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
Write-Host '  Tout echec apres la sauvegarde declenche un rollback automatique.'
if ($DryRun) {
    Write-Host 'Dry-run termine : rien n''a ete modifie. Relancer avec -Apply.'
    return
}
if (-not (Confirm-Action "Mettre a jour $AppName $installedVersion -> $newVersion ?")) {
    Write-Host 'Annule : rien n''a ete modifie.'
    return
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
