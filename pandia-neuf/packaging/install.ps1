<#
.SYNOPSIS
    Installe PandiaNeuf pour l'utilisateur courant, sans droits
    administrateur, dans %LOCALAPPDATA%\Programs\PandiaNeuf.

.DESCRIPTION
    Script prudent, en ASCII volontairement (encodage PowerShell 5.1) :
    - SANS -Apply : dry-run, il affiche le plan et ne touche a rien.
    - AVEC -Apply : demande confirmation (sauf -Yes), puis copie
      uniquement une liste blanche de fichiers dans le dossier
      PandiaNeuf, cree les raccourcis Bureau + Menu demarrer.
    - Associations de fichiers : uniquement avec
      -RegisterAssociations, uniquement sous HKCU, pour apparaitre
      dans "Ouvrir avec" et les reglages Windows. JAMAIS de
      UserChoice, JAMAIS HKLM, JAMAIS de choix par defaut force :
      le defaut appartient a l'utilisateur dans les reglages.
    - Ne supprime rien. N'arrete aucun processus : si PandiaNeuf
      tourne depuis le dossier d'installation, il refuse et
      demande de le fermer.
    - Identite separee de l'ancien Pandia (dossier, raccourcis et
      cles PandiaNeuf) : les deux canaux ne se melangent pas.

.EXAMPLE
    .\install.ps1
    Affiche le plan (dry-run), ne modifie rien.

.EXAMPLE
    .\install.ps1 -Apply -RegisterAssociations
    Installe apres confirmation et propose les associations.
#>
[CmdletBinding(SupportsShouldProcess = $true, ConfirmImpact = 'Medium')]
param(
    # Sans ce commutateur : dry-run, aucune modification.
    [switch]$Apply,
    # Saute la question de confirmation (a reserver aux tests relus).
    [switch]$Yes,
    # Dossier contenant pandia-neuf.exe / libmpv-2.dll (sinon cherche
    # a cote du script, dans le parent et target\release).
    [string]$SourceDir = '',
    # Chemin explicite de l'executable source, prioritaire.
    [string]$ExePath = '',
    # Version installee, ecrite dans le manifeste (semver).
    [string]$Version = '',
    # Enregistre "Ouvrir avec" sous HKCU (jamais force, voir ci-dessus).
    [switch]$RegisterAssociations,
    [switch]$NoDesktopShortcut,
    [switch]$NoStartMenuShortcut
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$AppName = 'PandiaNeuf'
$ExeName = 'PandiaNeuf.exe'
$LibMpvName = 'libmpv-2.dll'
$IconName = 'panda.ico'
$IconB64Name = 'panda.ico.b64.txt'
$PandaPngName = 'panda.png'
$LicencesName = 'LICENCES.txt'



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

function Register-InstalledAppEntry([string]$InstalledVersion,
        [string]$IconLocation) {
    $known = @($ExeName, $LibMpvName, $IconName, $PandaPngName,
        'uninstall.ps1', 'update.ps1', $LicencesName,
        'install-manifest.txt')
    $iconPath = $IconLocation -replace ',0$', ''
    Write-UninstallEntry $InstallDir $InstalledVersion `
        ('"' + $iconPath + '",0') $known
}

# Extensions proposees, alignees sur ASSOCIATIONS dans src/install.rs.
$VideoExts = @('.mkv', '.mp4', '.m4v', '.avi', '.mov', '.webm', '.wmv',
    '.flv', '.ts', '.m2ts', '.mpg', '.mpeg', '.3gp')
$AudioExts = @('.mp3', '.flac', '.ogg', '.oga', '.m4a', '.wav', '.opus',
    '.aac', '.wma')
$PlaylistExts = @('.m3u', '.m3u8', '.pls')

if ($WhatIfPreference) { $Apply = $false }
$DryRun = -not $Apply

function Write-Step([string]$Message) {
    if ($DryRun) { Write-Host "[DRY-RUN] $Message" }
    else { Write-Host "[APPLY]   $Message" }
}

function Assert-ExactInstallDir([string]$Dir, [string]$LocalAppData) {
    $expected = Join-Path $LocalAppData 'Programs\PandiaNeuf'
    $full = [System.IO.Path]::GetFullPath($Dir)
    $expectedFull = [System.IO.Path]::GetFullPath($expected)
    if ($full -ine $expectedFull) {
        throw "Refus : dossier d'installation inattendu '$full' (attendu '$expectedFull')."
    }
    return $full
}

function Assert-InsideInstallDir([string]$Path, [string]$InstallDir) {
    $full = [System.IO.Path]::GetFullPath($Path)
    $prefix = [System.IO.Path]::GetFullPath($InstallDir).TrimEnd('\') + '\'
    if (-not $full.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Refus : '$full' est hors du dossier PandiaNeuf '$InstallDir'."
    }
    return $full
}

function Find-SourceFile([string[]]$Names, [string[]]$Dirs) {
    foreach ($dir in $Dirs) {
        if ([string]::IsNullOrWhiteSpace($dir)) { continue }
        foreach ($name in $Names) {
            $candidate = Join-Path $dir $name
            if (Test-Path -LiteralPath $candidate -PathType Leaf) {
                return [System.IO.Path]::GetFullPath($candidate)
            }
        }
    }
    return $null
}

function Confirm-Action([string]$Question) {
    if ($Yes) { return $true }
    $answer = Read-Host "$Question (oui/non)"
    return ($answer -match '^(o|oui|y|yes)$')
}

# --- Preconditions ---------------------------------------------------

if ([string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
    throw 'LOCALAPPDATA introuvable : installation par utilisateur impossible.'
}
$InstallDir = Assert-ExactInstallDir `
    (Join-Path $env:LOCALAPPDATA 'Programs\PandiaNeuf') $env:LOCALAPPDATA

if ($Version -ne '' -and $Version -notmatch '^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$') {
    throw "Version invalide '$Version' (semver attendu, ex. 0.9.0)."
}

# Version de verite : VERSION.txt du paquet quand il existe.
# -Version explicite doit concorder, sinon refus ; installation
# depuis un paquet sans version = refus (update.ps1 en depend).
$versionFile = $null
foreach ($dir in @($SourceDir, $PSScriptRoot)) {
    if ($dir -and (Test-Path -LiteralPath (Join-Path $dir 'VERSION.txt') -PathType Leaf)) {
        $versionFile = Join-Path $dir 'VERSION.txt'
        break
    }
}
if ($versionFile) {
    $versionRaw = Get-Content -LiteralPath $versionFile -TotalCount 1
    if (-not $versionRaw -or
            $versionRaw.Trim() -notmatch '^PandiaNeuf (\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?)$') {
        throw "VERSION.txt illisible : $versionFile. Rien modifie."
    }
    $packageVersion = $Matches[1]
    if ($Version -ne '' -and $Version -ne $packageVersion) {
        throw "Refus : -Version $Version ne concorde pas avec VERSION.txt ($packageVersion). Rien modifie."
    }
    $Version = $packageVersion
}
Assert-UninstallEntryOwnership $InstallDir
$parentDir = Split-Path -Parent $PSScriptRoot
$searchDirs = @($SourceDir, $PSScriptRoot, $parentDir,
    (Join-Path $parentDir 'target\release'),
    (Join-Path $parentDir 'assets')) |
    Where-Object { -not [string]::IsNullOrWhiteSpace($_) }

# Sources : tout est verifie AVANT la moindre modification.
$exeSource = $null
if ($ExePath -ne '') {
    if (-not (Test-Path -LiteralPath $ExePath -PathType Leaf)) {
        throw "Executable introuvable : $ExePath"
    }
    $exeSource = [System.IO.Path]::GetFullPath($ExePath)
} else {
    $exeSource = Find-SourceFile @('pandia-neuf.exe', $ExeName) $searchDirs
}
if ($null -eq $exeSource) {
    throw 'pandia-neuf.exe introuvable (utiliser -SourceDir ou -ExePath). Rien modifie.'
}
$exeDir = Split-Path -Parent $exeSource
$libMpvSource = Find-SourceFile @($LibMpvName) (@($exeDir) + $searchDirs)
if ($null -eq $libMpvSource) {
    throw "$LibMpvName introuvable : libmpv embarquee obligatoire a cote de l'executable. Rien modifie."
}
$iconSource = Find-SourceFile @($IconName) (@($exeDir) + $searchDirs)
$iconB64Source = Find-SourceFile @($IconB64Name) (@($exeDir) + $searchDirs)
$pandaSource = Find-SourceFile @($PandaPngName) (@($exeDir) + $searchDirs)
$licencesSource = Find-SourceFile @($LicencesName) (@($exeDir) + $searchDirs)
# Mode paquet : les fichiers optionnels ne viennent que du paquet
# lui-meme, jamais d'un dossier voisin non verifie par les sommes.
if ($versionFile) {
    foreach ($var in @('iconSource', 'iconB64Source', 'pandaSource',
            'licencesSource')) {
        $value = Get-Variable -Name $var -ValueOnly
        if ($null -ne $value -and
                (Split-Path -Parent $value) -ine $exeDir) {
            Set-Variable -Name $var -Value $null
        }
    }
}
$uninstallSource = Join-Path $PSScriptRoot 'uninstall.ps1'
$updateSource = Join-Path $PSScriptRoot 'update.ps1'

# Integrite du paquet : si SHA256SUMS.txt est present a cote de
# l'executable (paquet assemble par package.ps1), chaque fichier
# liste est verifie AVANT toute modification, dry-run compris.
# Empreinte differente, fichier liste absent, ligne malformee,
# nom hors liste blanche ou doublon = refus franc, rien modifie.
# Honnete : cela detecte une copie corrompue ou incomplete, ce
# n'est pas une signature (qui peut modifier un fichier peut
# aussi modifier SHA256SUMS.txt) ; la signature reste a faire.
$sumsPath = Join-Path $exeDir 'SHA256SUMS.txt'
$integrityChecked = 0
if (Test-Path -LiteralPath $sumsPath -PathType Leaf) {
    $allowedNames = @('PandiaNeuf.exe', 'libmpv-2.dll', 'install.ps1',
        'uninstall.ps1', 'update.ps1', 'LICENCES.txt',
        'panda.ico.b64.txt', 'panda.ico', 'panda.png',
        'README.md', 'VERSION.txt', 'portable.txt')
    $seenNames = @{}
    foreach ($rawLine in (Get-Content -LiteralPath $sumsPath)) {
        # Tolere CRLF/LF et espaces de fin (fichier passe par un
        # autre systeme) sans relacher le format utile.
        $line = $rawLine.Trim()
        if ($line -eq '') { continue }
        if ($line -notmatch '^([0-9a-fA-F]{64})  ([A-Za-z0-9._-]+)$') {
            throw "SHA256SUMS.txt malforme, ligne refusee : $line"
        }
        $expectedHash = $Matches[1].ToLowerInvariant()
        $name = $Matches[2]
        if ($allowedNames -notcontains $name) {
            throw "SHA256SUMS.txt : nom hors liste blanche refuse : $name"
        }
        if ($seenNames.ContainsKey($name)) {
            throw "SHA256SUMS.txt : doublon refuse : $name"
        }
        $seenNames[$name] = $true
        $target = if ($name -eq $ExeName) { $exeSource }
                  else { Join-Path $exeDir $name }
        if (-not (Test-Path -LiteralPath $target -PathType Leaf)) {
            throw "Paquet incomplet : $name liste dans SHA256SUMS.txt mais absent. Rien modifie."
        }
        if ((Get-Item -LiteralPath $target -Force).Attributes -band
            [System.IO.FileAttributes]::ReparsePoint) {
            throw "Lien refuse dans le paquet : $name. Rien modifie."
        }
        try {
            $actualHash = (Get-FileHash -LiteralPath $target -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant()
        } catch {
            throw "Empreinte illisible pour $name : $($_.Exception.Message) Rien modifie."
        }
        if ($actualHash -ne $expectedHash) {
            throw "Integrite refusee : $name ne correspond pas a SHA256SUMS.txt (copie corrompue ou modifiee). Rien modifie."
        }
        $integrityChecked++
    }
    if (-not $seenNames.ContainsKey($ExeName) -or
        -not $seenNames.ContainsKey($LibMpvName)) {
        throw 'SHA256SUMS.txt incomplet : executable et libmpv-2.dll doivent y figurer. Rien modifie.'
    }
}

# Marqueur portable present dans le paquet : contenu valide
# exige (premiere ligne exacte, casse libre, comme l'app),
# sinon refus avant modification. Il n'est jamais copie
# dans l'installation : une copie installee utilise le profil.
$portableMarker = Join-Path $exeDir 'portable.txt'
if (Test-Path -LiteralPath $portableMarker -PathType Leaf) {
    $markerLine = Get-Content -LiteralPath $portableMarker -TotalCount 1
    if (-not $markerLine -or $markerLine.Trim() -ine 'Pandia portable') {
        throw 'portable.txt invalide : premiere ligne Pandia portable attendue. Rien modifie.'
    }
}

# Liste blanche : source -> destination, destination toujours dans
# le dossier PandiaNeuf (verifie une a une plus bas).
$copies = @(
    @{ Source = $exeSource;    Dest = $ExeName;    Required = $true }
    @{ Source = $libMpvSource; Dest = $LibMpvName; Required = $true }
)
if ($null -ne $iconSource) {
    $copies += @{ Source = $iconSource; Dest = $IconName; Required = $false }
}
if ($null -ne $pandaSource) {
    $copies += @{ Source = $pandaSource; Dest = $PandaPngName; Required = $false }
}
if ($null -ne $licencesSource) {
    $copies += @{ Source = $licencesSource; Dest = $LicencesName; Required = $false }
}
if (-not (Test-Path -LiteralPath $uninstallSource -PathType Leaf)) {
    throw 'Paquet incomplet : uninstall.ps1 absent, entree Applications installees impossible. Rien modifie.'
}
$copies += @{ Source = $uninstallSource; Dest = 'uninstall.ps1'; Required = $true }
if (Test-Path -LiteralPath $updateSource -PathType Leaf) {
    $copies += @{ Source = $updateSource; Dest = 'update.ps1'; Required = $false }
}

# Mode paquet (VERSION.txt present) : sommes obligatoires et
# chaque source reellement copiee/decodee doit y figurer avec
# l'empreinte de la source copiee, pas d'un homonyme ailleurs.
if ($versionFile) {
    if ($integrityChecked -eq 0) {
        throw 'Paquet sans SHA256SUMS.txt verifie : installation refusee. Rien modifie.'
    }
    $sumsByName = @{}
    foreach ($rawLine in Get-Content -LiteralPath $sumsPath) {
        $line = $rawLine.Trim()
        if ($line -match '^([0-9a-fA-F]{64})  ([A-Za-z0-9._-]+)$') {
            $sumsByName[$Matches[2]] = $Matches[1].ToLowerInvariant()
        }
    }
    if ((Test-Path -LiteralPath $portableMarker -PathType Leaf) -and
            -not $sumsByName.ContainsKey('portable.txt')) {
        throw 'Integrite refusee : portable.txt present dans le paquet mais absent de SHA256SUMS.txt. Rien modifie.'
    }
    foreach ($copy in $copies) {
        if (-not $sumsByName.ContainsKey($copy.Dest)) {
            throw "Integrite refusee : $($copy.Dest) copie mais absent de SHA256SUMS.txt. Rien modifie."
        }
        $actual = (Get-FileHash -LiteralPath $copy.Source -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -ne $sumsByName[$copy.Dest]) {
            throw "Integrite refusee : la source copiee pour $($copy.Dest) ne correspond pas a SHA256SUMS.txt. Rien modifie."
        }
    }
    if ($null -eq $iconSource -and $null -ne $iconB64Source) {
        if (-not $sumsByName.ContainsKey($IconB64Name)) {
            throw "Integrite refusee : $IconB64Name decode mais absent de SHA256SUMS.txt. Rien modifie."
        }
        $actual = (Get-FileHash -LiteralPath $iconB64Source -Algorithm SHA256).Hash.ToLowerInvariant()
        if ($actual -ne $sumsByName[$IconB64Name]) {
            throw "Integrite refusee : la source decodee $IconB64Name ne correspond pas a SHA256SUMS.txt. Rien modifie."
        }
    }
}
if ($Apply -and [string]::IsNullOrWhiteSpace($Version)) {
    throw 'Version inconnue : fournir -Version ou un paquet avec VERSION.txt. Rien modifie.'
}
# Destinations : aucun lien preexistant suivi.
foreach ($copy in $copies) {
    $destPath = Join-Path $InstallDir $copy.Dest
    if (Test-Path -LiteralPath $destPath) {
        $item = Get-Item -LiteralPath $destPath -Force
        if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
            throw "Refus : $destPath est un lien (reparse point). Rien modifie."
        }
    }
}
foreach ($extra in @($IconName, 'install-manifest.txt')) {
    $destPath = Join-Path $InstallDir $extra
    if (Test-Path -LiteralPath $destPath) {
        $item = Get-Item -LiteralPath $destPath -Force
        if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
            throw "Refus : $destPath est un lien (reparse point). Rien modifie."
        }
    }
}
$desktopDir = [System.Environment]::GetFolderPath('Desktop')
$programsDir = [System.Environment]::GetFolderPath('Programs')
$shortcuts = @()
if (-not $NoDesktopShortcut -and $desktopDir) {
    $shortcuts += Join-Path $desktopDir 'PandiaNeuf.lnk'
}
if (-not $NoStartMenuShortcut -and $programsDir) {
    $shortcuts += Join-Path $programsDir 'PandiaNeuf.lnk'
}

# PandiaNeuf deja lance depuis le dossier vise : on ne tue rien,
# on demande de fermer (les fichiers seraient verrouilles).
$running = Get-Process -Name 'PandiaNeuf', 'pandia-neuf' -ErrorAction SilentlyContinue |
    Where-Object {
        try { $_.Path -and $_.Path.StartsWith($InstallDir.TrimEnd('\') + '\', [System.StringComparison]::OrdinalIgnoreCase) }
        catch { $false }
    }
if ($running) {
    if ($Apply) {
        throw 'PandiaNeuf tourne depuis le dossier d''installation : fermez-le puis relancez. Aucun processus arrete par ce script.'
    }
    Write-Warning 'PandiaNeuf tourne depuis le dossier vise : a fermer avant un -Apply.'
}

# Version de verite unique, verifiee avant tout plan/copie.
if ($Version) { Assert-ExeVersionMatches $exeSource $Version }
# Icone decodee et validee AVANT toute copie : un base64
# corrompu refuse ici, installation existante intacte, jamais
# apres ecrasement des binaires.
$iconBytes = $null
if ($null -eq $iconSource -and $null -ne $iconB64Source) {
    $payload = (Get-Content -LiteralPath $iconB64Source |
        ForEach-Object { $_.Trim() } |
        Where-Object { $_ -ne '' -and -not $_.StartsWith('#') }) -join ''
    try { $iconBytes = [Convert]::FromBase64String($payload) }
    catch { throw "$IconB64Name ne decode pas en base64 valide. Rien modifie." }
    $iconCount = if ($iconBytes.Length -ge 6) {
        [System.BitConverter]::ToUInt16($iconBytes, 4) } else { 0 }
    if ($iconBytes.Length -le 6 -or $iconBytes[0] -ne 0 -or $iconBytes[1] -ne 0 -or
        $iconBytes[2] -ne 1 -or $iconBytes[3] -ne 0 -or $iconCount -lt 1 -or
        $iconBytes.Length -lt (6 + 16 * $iconCount)) {
        throw "$IconB64Name ne decode pas en ICO valide. Rien modifie."
    }
    for ($i = 0; $i -lt $iconCount; $i++) {
        $entry = 6 + 16 * $i
        $size = [System.BitConverter]::ToUInt32($iconBytes, $entry + 8)
        $offset = [System.BitConverter]::ToUInt32($iconBytes, $entry + 12)
        if ($size -lt 1 -or $offset -lt (6 + 16 * $iconCount) -or
            ([int64]$offset + $size) -gt $iconBytes.Length) {
            throw "$IconB64Name ICO tronque (entree $i hors fichier). Rien modifie."
        }
    }
}

# --- Plan affiche -----------------------------------------------------

Write-Host "Installation $AppName (par utilisateur, sans administrateur)"
Write-Host "  Dossier : $InstallDir"
if ($integrityChecked -gt 0) {
    Write-Host "  Integrite : $integrityChecked fichier(s) verifies contre SHA256SUMS.txt (copie corrompue detectee, pas une signature)."
} else {
    Write-Warning 'SHA256SUMS.txt absent a cote de l''executable : integrite du paquet non verifiee.'
}
foreach ($copy in $copies) {
    Write-Step "Copier $($copy.Source) -> $(Join-Path $InstallDir $copy.Dest)"
}
if ($null -eq $iconSource -and $null -ne $iconB64Source) {
    Write-Step "Decoder $iconB64Source -> $(Join-Path $InstallDir $IconName) (icone panda multi-tailles versionnee en base64 texte)"
}
if ($null -eq $iconSource -and $null -eq $iconB64Source) {
    Write-Warning "$IconName absent du paquet : les raccourcis utiliseront l'icone de l'executable. Fournir un panda.ico detoure multi-tailles pour l'icone panda."
}
if ($null -eq $licencesSource) {
    Write-Warning "$LicencesName absent du paquet : les licences des composants ne seront pas installees."
}
foreach ($shortcut in $shortcuts) {
    Write-Step "Raccourci $shortcut -> $(Join-Path $InstallDir $ExeName)"
}
if ($RegisterAssociations) {
    Write-Step 'Enregistrer "Ouvrir avec" sous HKCU (ProgID PandiaNeuf.Video/.Audio/.Playlist, capacites).'
    Write-Host '  Aucun defaut force : pas de UserChoice, pas de HKLM. Le choix par defaut se fait dans Parametres > Applications par defaut.'
} else {
    Write-Host '  Associations : non demandees (-RegisterAssociations pour les proposer, jamais forcees).'
}
Write-Step "Ecrire le manifeste $(Join-Path $InstallDir 'install-manifest.txt')"
Write-Step "Enregistrer PandiaNeuf dans Parametres > Applications installees (HKCU, version, icone panda, taille, desinstallation)."

if ($DryRun) {
    Write-Host 'Dry-run termine : rien n''a ete modifie. Relancer avec -Apply pour installer.'
    return
}

if (-not (Confirm-Action "Installer $AppName dans $InstallDir ?")) {
    Write-Host 'Annule : rien n''a ete modifie.'
    return
}

# --- Application ------------------------------------------------------

New-Item -ItemType Directory -Path $InstallDir -Force | Out-Null
# Refus si le dossier est un lien/reparse : les copies iraient ailleurs.
if ((Get-Item -LiteralPath $InstallDir).Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
    throw "Refus : $InstallDir est un lien (reparse point)."
}

foreach ($copy in $copies) {
    $dest = Assert-InsideInstallDir (Join-Path $InstallDir $copy.Dest) $InstallDir
    Copy-Item -LiteralPath $copy.Source -Destination $dest -Force
    Write-Host "Copie : $dest"
}

$exeDest = Join-Path $InstallDir $ExeName
$iconDest = Assert-InsideInstallDir (Join-Path $InstallDir $IconName) $InstallDir
if ($null -ne $iconBytes) {
    # Octets deja valides avant les copies ; ecrits a chaque
    # installation pour que l'icone suive le paquet installe.
    [System.IO.File]::WriteAllBytes($iconDest, $iconBytes)
    Write-Host "Icone decodee : $iconDest"
}
$iconLocation = if (Test-Path -LiteralPath $iconDest) { "$iconDest,0" } else { "$exeDest,0" }
if ($shortcuts.Count -gt 0) {
    $shell = New-Object -ComObject WScript.Shell
    if ($null -eq $licencesSource) {
    Write-Warning "$LicencesName absent du paquet : les licences des composants ne seront pas installees."
}
foreach ($shortcut in $shortcuts) {
        if ((Split-Path -Leaf $shortcut) -ine 'PandiaNeuf.lnk') {
            throw "Refus : raccourci inattendu '$shortcut'."
        }
        $link = $shell.CreateShortcut($shortcut)
        $link.TargetPath = $exeDest
        $link.WorkingDirectory = $InstallDir
        $link.IconLocation = $iconLocation
        $link.Description = 'Lecteur multimedia Pandia'
        $link.Save()
        Write-Host "Raccourci cree : $shortcut"
    }
}

if ($RegisterAssociations) {
    $command = '"' + $exeDest + '" "%1"'
    $iconValue = '"' + $iconDest + '",0'
    $families = @(
        @{ ProgId = 'PandiaNeuf.Video';    Desc = 'Video Pandia';            Exts = $VideoExts }
        @{ ProgId = 'PandiaNeuf.Audio';    Desc = 'Audio Pandia';            Exts = $AudioExts }
        @{ ProgId = 'PandiaNeuf.Playlist'; Desc = 'Liste de lecture Pandia'; Exts = $PlaylistExts }
    )
    foreach ($family in $families) {
        $base = "HKCU:\Software\Classes\$($family.ProgId)"
        New-Item -Path $base -Force | Out-Null
        Set-Item -Path $base -Value $family.Desc
        New-Item -Path "$base\DefaultIcon" -Force | Out-Null
        Set-Item -Path "$base\DefaultIcon" -Value $iconValue
        New-Item -Path "$base\shell\open\command" -Force | Out-Null
        New-ItemProperty -Path "$base\shell\open" -Name 'FriendlyAppName' `
            -Value 'Pandia' -PropertyType String -Force | Out-Null
        Set-Item -Path "$base\shell\open\command" -Value $command
    }
    $appKey = "HKCU:\Software\Classes\Applications\$ExeName"
    New-Item -Path "$appKey\shell\open\command" -Force | Out-Null
    Set-Item -Path "$appKey\shell\open\command" -Value $command
    New-Item -Path "$appKey\SupportedTypes" -Force | Out-Null
    $capsKey = "HKCU:\Software\$AppName\Capabilities"
    New-Item -Path "$capsKey\FileAssociations" -Force | Out-Null
    New-ItemProperty -Path $capsKey -Name 'ApplicationName' -Value 'Pandia' `
        -PropertyType String -Force | Out-Null
    New-ItemProperty -Path $capsKey -Name 'ApplicationDescription' `
        -Value 'Lecteur multimedia Pandia' -PropertyType String -Force | Out-Null
    foreach ($family in $families) {
        foreach ($ext in $family.Exts) {
            New-ItemProperty -Path "$appKey\SupportedTypes" -Name $ext -Value '' `
                -PropertyType String -Force | Out-Null
            New-ItemProperty -Path "$capsKey\FileAssociations" -Name $ext `
                -Value $family.ProgId -PropertyType String -Force | Out-Null
        }
    }
    New-Item -Path 'HKCU:\Software\RegisteredApplications' -Force | Out-Null
    New-ItemProperty -Path 'HKCU:\Software\RegisteredApplications' -Name $AppName `
        -Value "Software\$AppName\Capabilities" -PropertyType String -Force | Out-Null
    Write-Host 'Associations proposees sous HKCU (aucun defaut force).'
}

$manifestPath = Assert-InsideInstallDir (Join-Path $InstallDir 'install-manifest.txt') $InstallDir
$manifestLines = @(
    "app=$AppName"
    "version=$Version"
    "install_dir=$InstallDir"
) + ($copies | ForEach-Object { "file=$($_.Dest)" }) +
    $(if ($null -eq $iconSource -and $null -ne $iconB64Source) { @("file=$IconName") } else { @() }) +
    @('file=install-manifest.txt')
Set-Content -LiteralPath $manifestPath -Value $manifestLines -Encoding ASCII
Write-Host "Manifeste ecrit : $manifestPath"
Register-InstalledAppEntry $Version $iconLocation
Write-Host "Installation terminee : $exeDest"
