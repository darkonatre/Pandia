<#
.SYNOPSIS
    Desinstalle PandiaNeuf proprement, pour l'utilisateur courant.

.DESCRIPTION
    Script prudent, en ASCII volontairement (encodage PowerShell 5.1) :
    - SANS -Apply : dry-run, il affiche ce qui serait retire et ne
      touche a rien.
    - AVEC -Apply : demande confirmation (sauf -Yes), puis retire
      uniquement, propriete stricte verifiee et reverifiee avant
      chaque retrait : les raccourcis PandiaNeuf.lnk (Bureau +
      Menu demarrer) dont la cible lue est exactement
      l'executable installe (etranger, relatif, illisible ou lien
      = conserve et signale, jamais retire), les cles HKCU creees
      par install.ps1 seulement si leur inventaire est exactement
      le notre (ProgID, capacites, RegisteredApplications, cle
      Applications : valeur/sous-cle inconnue ou commande
      etrangere = conservee et signalee, aucune suppression
      recursive aveugle), et les fichiers connus
      (liste blanche + manifeste) dans
      le dossier choisi a l'installation (defaut %LOCALAPPDATA%\Programs\PandiaNeuf).
    - Aucune suppression hors du dossier PandiaNeuf : chaque cible
      est verifiee une a une, les liens (reparse points) sont
      refuses, un dossier contenant des fichiers inconnus est
      laisse en place avec un avertissement.
    - Donnees utilisateur (%APPDATA%\PandiaNeuf : reglages,
      historique) conservees par defaut. -PurgeData les supprime,
      avec une confirmation tapee supplementaire.
    - N'arrete aucun processus : si PandiaNeuf tourne depuis le
      dossier vise, il refuse et demande de le fermer.
    - Cle Applications (Jump List) retiree seulement si elle
      est exactement la notre (commande/icone/nom/types
      verifies) et sans -KeepAssociations ; etrangere ou
      partielle incoherente = laissee intacte.
    - Ne touche ni a l'ancien Pandia, ni a UserChoice/HKLM : si
      l'utilisateur avait choisi Pandia par defaut, Windows
      proposera un autre lecteur a la prochaine ouverture.

.EXAMPLE
    .\uninstall.ps1
    Affiche le plan (dry-run), ne modifie rien.

.EXAMPLE
    .\uninstall.ps1 -Apply
    Desinstalle apres confirmation, donnees conservees.
#>
[CmdletBinding(SupportsShouldProcess = $true, ConfirmImpact = 'High')]
param(
    # Sans ce commutateur : dry-run, aucune modification.
    [switch]$Apply,
    # Saute la question de confirmation (la purge exige en plus
    # de taper SUPPRIMER, sauf si -Yes est donne explicitement).
    [switch]$Yes,
    # Supprime aussi %APPDATA%\PandiaNeuf (reglages, historique).
    [switch]$PurgeData,
    # Garde les cles "Ouvrir avec" HKCU au lieu de les retirer.
    [switch]$KeepAssociations,
    # Dossier exact PandiaNeuf, sinon script installe, registre, defaut.
    [string]$InstallDir = ''
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$AppName = 'PandiaNeuf'
$ExeName = 'PandiaNeuf.exe'
$UninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\PandiaNeuf'
$ApplicationsKey = "HKCU:\Software\Classes\Applications\$ExeName"
# Types connus (validation de propriete seulement, aligne
# sur install.ps1/install.rs, .3gp compris).
$VideoExts = @('.mkv', '.mp4', '.m4v', '.avi', '.mov', '.webm',
    '.wmv', '.flv', '.ts', '.m2ts', '.mpg', '.mpeg', '.3gp')
$AudioExts = @('.mp3', '.flac', '.ogg', '.oga', '.m4a', '.wav',
    '.opus', '.aac', '.wma')
$PlaylistExts = @('.m3u', '.m3u8', '.pls')
$AssociationExts = @($VideoExts + $AudioExts + $PlaylistExts)
# Familles ProgID exactement comme install.ps1 les ecrit.
$AssociationFamilies = @(
    @{ ProgId = 'PandiaNeuf.Video';    Desc = 'Video Pandia';            Exts = $VideoExts }
    @{ ProgId = 'PandiaNeuf.Audio';    Desc = 'Audio Pandia';            Exts = $AudioExts }
    @{ ProgId = 'PandiaNeuf.Playlist'; Desc = 'Liste de lecture Pandia'; Exts = $PlaylistExts }
)

# Fichiers connus pouvant etre retires du dossier d'installation.
# Tout autre fichier present bloque le retrait du dossier (il est
# laisse en place), jamais supprime en silence.
$KnownFiles = @($ExeName, 'libmpv-2.dll', 'panda.ico', 'panda.png',
    'uninstall.ps1', 'update.ps1', 'install-manifest.txt',
    'LICENCES.txt', 'NOTICES-TIERS.txt',
    'pandia-startup.log', 'pandia-neuf-crash.log')

if ($WhatIfPreference) { $Apply = $false }
$DryRun = -not $Apply

function Write-Step([string]$Message) {
    if ($DryRun) { Write-Host "[DRY-RUN] $Message" }
    else { Write-Host "[APPLY]   $Message" }
}

function Assert-ExactDir([string]$Dir, [string]$Parent, [string]$Relative) {
    $expected = Join-Path $Parent $Relative
    $full = [System.IO.Path]::GetFullPath($Dir)
    $expectedFull = [System.IO.Path]::GetFullPath($expected)
    if ($full -ine $expectedFull) {
        throw "Refus : dossier inattendu '$full' (attendu '$expectedFull')."
    }
    return $full
}

function Assert-InsideDir([string]$Path, [string]$Dir) {
    $full = [System.IO.Path]::GetFullPath($Path)
    $prefix = [System.IO.Path]::GetFullPath($Dir).TrimEnd('\') + '\'
    if (-not $full.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw "Refus : '$full' est hors du dossier '$Dir'."
    }
    return $full
}

function Assert-NotReparsePoint([string]$Path) {
    if (Test-Path -LiteralPath $Path) {
        $item = Get-Item -LiteralPath $Path -Force
        if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
            throw "Refus : '$Path' est un lien (reparse point), suppression annulee."
        }
    }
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
        throw 'Refus : dossier reseau interdit, choisir un disque local.'
    }
    if ($candidate -notmatch '^[A-Za-z]:\\') {
        throw "Refus : dossier d'installation absolu attendu, par exemple D:\Applications."
    }
    if ($candidate -match '[<>"|?*]') {
        throw "Refus : dossier d'installation contenant un caractere interdit."
    }
    $segments = @($candidate.Substring(3).Split('\') |
        Where-Object { $_ -ne '' })
    foreach ($segment in $segments) {
        if ($segment -in @('.', '..') -or $segment.EndsWith('.') -or
                $segment.EndsWith(' ')) {
            throw "Refus : nom de dossier Windows invalide '$segment'."
        }
        $stem = ($segment.Split('.')[0]).ToUpperInvariant()
        if ($stem -in @('CON','PRN','AUX','NUL','COM1','COM2','COM3',
                'COM4','COM5','COM6','COM7','COM8','COM9','LPT1','LPT2',
                'LPT3','LPT4','LPT5','LPT6','LPT7','LPT8','LPT9')) {
            throw "Refus : nom de dossier reserve par Windows '$segment'."
        }
    }
    if ($segments.Count -gt 0 -and $segments[0].ToLowerInvariant() -in @(
            'windows','program files','program files (x86)','programdata',
            'system volume information','$recycle.bin','recovery')) {
        throw "Refus : dossier systeme interdit, Pandia s'installe pour ton compte sans administrateur."
    }
    if ($segments.Count -eq 0 -or $segments[-1] -ine 'PandiaNeuf') {
        $segments += 'PandiaNeuf'
    } else {
        $segments[-1] = 'PandiaNeuf'
    }
    $full = $candidate.Substring(0,2).ToUpperInvariant() + '\' +
        ($segments -join '\')
    if ($full.Length -gt 240) {
        throw "Refus : dossier d'installation trop long."
    }
    $probe = $full
    while ($probe -and $probe.Length -gt 3) {
        if (Test-Path -LiteralPath $probe) {
            $item = Get-Item -LiteralPath $probe -Force
            if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
                throw "Refus : '$probe' est un lien (reparse point)."
            }
        }
        $probe = Split-Path -Parent $probe
    }
    $drive = [System.IO.DriveInfo]::new($full.Substring(0, 3))
    if ($drive.DriveType -ne [System.IO.DriveType]::Fixed) {
        throw "Refus : disque fixe local requis, lecteur reseau ou amovible refuse."
    }
    return [System.IO.Path]::GetFullPath($full)
}


function Confirm-Action([string]$Question) {
    if ($Yes) { return $true }
    $answer = Read-Host "$Question (oui/non)"
    return ($answer -match '^(o|oui|y|yes)$')
}

# --- Cibles exactes, rien d'autre ------------------------------------

if ([string]::IsNullOrWhiteSpace($env:LOCALAPPDATA)) {
    throw 'LOCALAPPDATA introuvable.'
}
if ([string]::IsNullOrWhiteSpace($env:APPDATA)) {
    throw 'APPDATA introuvable.'
}
$InstallDir = Resolve-InstallDir $InstallDir `
    (Join-Path $env:LOCALAPPDATA 'Programs\PandiaNeuf') $true
$DataDir = Assert-ExactDir `
    (Join-Path $env:APPDATA 'PandiaNeuf') $env:APPDATA 'PandiaNeuf'
$ExeDest = Join-Path $InstallDir $ExeName

Assert-NotReparsePoint $InstallDir
if ($PurgeData) { Assert-NotReparsePoint $DataDir }

# Fichiers a retirer : liste blanche + manifeste relu prudemment
# (noms de fichiers simples uniquement, jamais de chemin).
$filesToRemove = [System.Collections.Generic.List[string]]::new()
foreach ($name in $KnownFiles) { $filesToRemove.Add($name) }
$manifestPath = Join-Path $InstallDir 'install-manifest.txt'
if (Test-Path -LiteralPath $manifestPath -PathType Leaf) {
    foreach ($line in Get-Content -LiteralPath $manifestPath) {
        if ($line -match '^file=(.+)$') {
            $name = $Matches[1].Trim()
            if ($name -match '^[A-Za-z0-9._-]+$' -and
                -not $filesToRemove.Contains($name)) {
                $filesToRemove.Add($name)
            }
        }
    }
}
# Dossiers de travail de mise a jour connus (dans PandiaNeuf
# uniquement) : retires seulement s'ils ne contiennent que des
# fichiers, verifies un a un au moment de supprimer.
$updateDirs = @()
if (Test-Path -LiteralPath $InstallDir -PathType Container) {
    $updateDirs = Get-ChildItem -LiteralPath $InstallDir -Directory -Force |
        Where-Object { $_.Name -match '^\.update-(staging-.+|backup(-.+)?)$' } |
        ForEach-Object { $_.FullName }
}

$desktopDir = [System.Environment]::GetFolderPath('Desktop')
$programsDir = [System.Environment]::GetFolderPath('Programs')
$shortcutCandidates = @()
foreach ($dir in @($desktopDir, $programsDir)) {
    if ($dir) {
        $candidate = Join-Path $dir 'PandiaNeuf.lnk'
        if (Test-Path -LiteralPath $candidate) {
            $shortcutCandidates += $candidate
        }
    }
}

function Test-ApplicationsKeyOurs {
    # Retrait seulement si la cle Applications est
    # exactement la notre (meme propriete stricte
    # qu'install/update, en verdict booleen) : commande
    # exacte vers l'executable installe, FriendlyAppName
    # et icone a nous si presents, SupportedTypes de
    # types connus seulement, aucune valeur/sous-cle
    # inconnue, aucun NoOpenWith. Etrangere ou partielle
    # incoherente = laissee intacte.
    if (-not (Test-Path $ApplicationsKey)) { return $false }
    try {
        $expectedCommand = '"' + $ExeDest + '" "%1"'
        $expectedIcons = @(
            ('"' + (Join-Path $InstallDir 'panda.ico') + '",0'),
            ('"' + $ExeDest + '",0'))
        $root = Get-Item $ApplicationsKey
        foreach ($name in @($root.GetSubKeyNames())) {
            if ($name -notin @('DefaultIcon', 'shell',
                    'SupportedTypes')) { return $false }
        }
        foreach ($name in @($root.GetValueNames())) {
            if ($name -ne 'FriendlyAppName') { return $false }
        }
        if (@($root.GetValueNames()) -contains 'FriendlyAppName') {
            if ($root.GetValueKind('FriendlyAppName') -ne
                    [Microsoft.Win32.RegistryValueKind]::String -or
                    [string]$root.GetValue('FriendlyAppName') -ine
                        'Pandia') { return $false }
        }
        if (Test-Path "$ApplicationsKey\DefaultIcon") {
            $icon = Get-Item "$ApplicationsKey\DefaultIcon"
            if (@($icon.GetSubKeyNames()).Count -gt 0) {
                return $false
            }
            foreach ($name in @($icon.GetValueNames())) {
                if ($name -ne '') { return $false }
            }
            if (@($icon.GetValueNames()) -contains '') {
                if ($icon.GetValueKind('') -ne
                        [Microsoft.Win32.RegistryValueKind]::String -or
                        [string]$icon.GetValue('') -notin
                            $expectedIcons) { return $false }
            }
        }
        if (Test-Path "$ApplicationsKey\shell") {
            $shell = Get-Item "$ApplicationsKey\shell"
            foreach ($name in @($shell.GetSubKeyNames())) {
                if ($name -ne 'open') { return $false }
            }
            if (@($shell.GetValueNames()).Count -gt 0) {
                return $false
            }
        }
        if (Test-Path "$ApplicationsKey\shell\open") {
            $open = Get-Item "$ApplicationsKey\shell\open"
            foreach ($name in @($open.GetSubKeyNames())) {
                if ($name -ne 'command') { return $false }
            }
            foreach ($name in @($open.GetValueNames())) {
                if ($name -ne 'FriendlyAppName') { return $false }
            }
            if (@($open.GetValueNames()) -contains
                    'FriendlyAppName') {
                if ($open.GetValueKind('FriendlyAppName') -ne
                        [Microsoft.Win32.RegistryValueKind]::String -or
                        [string]$open.GetValue('FriendlyAppName') -ine
                            'Pandia') { return $false }
            }
        }
        if (-not (Test-Path "$ApplicationsKey\shell\open\command")) {
            return $false
        }
        $command = Get-Item "$ApplicationsKey\shell\open\command"
        if (@($command.GetSubKeyNames()).Count -gt 0) {
            return $false
        }
        foreach ($name in @($command.GetValueNames())) {
            if ($name -ne '') { return $false }
        }
        if (@($command.GetValueNames()) -notcontains '' -or
                $command.GetValueKind('') -ne
                    [Microsoft.Win32.RegistryValueKind]::String -or
                [string]$command.GetValue('') -ine
                    $expectedCommand) { return $false }
        if (Test-Path "$ApplicationsKey\SupportedTypes") {
            $types = Get-Item "$ApplicationsKey\SupportedTypes"
            if (@($types.GetSubKeyNames()).Count -gt 0) {
                return $false
            }
            foreach ($name in @($types.GetValueNames())) {
                if ($name -notin $AssociationExts -or
                        $types.GetValueKind($name) -ne
                            [Microsoft.Win32.RegistryValueKind]::String -or
                        [string]$types.GetValue($name) -ne '') {
                    return $false
                }
            }
        }
        return $true
    } catch {
        return $false
    }
}

function Get-ShortcutVerdict([string]$ShortcutPath) {
    # Propriete stricte d'un raccourci : retire seulement
    # si fichier regulier (jamais un lien reparse, jamais
    # un dossier) dont la cible lue est exactement
    # l'executable installe. Etranger, cible relative
    # (jamais resolue contre le dossier courant), vide ou
    # illisible = conserve et signale, pas retire.
    if ((Split-Path -Leaf $ShortcutPath) -ine 'PandiaNeuf.lnk') {
        return @{ Ours = $false; Reason = 'nom inattendu' }
    }
    try {
        $item = Get-Item -LiteralPath $ShortcutPath -Force `
            -ErrorAction Stop
    } catch {
        return @{ Ours = $false; Reason = 'illisible' }
    }
    if ($item.Attributes -band
            [System.IO.FileAttributes]::ReparsePoint) {
        return @{ Ours = $false; Reason = 'lien (reparse point)' }
    }
    if (-not (Test-Path -LiteralPath $ShortcutPath -PathType Leaf)) {
        return @{ Ours = $false; Reason = "n'est pas un fichier" }
    }
    try {
        $shell = New-Object -ComObject WScript.Shell
        $target = $shell.CreateShortcut($ShortcutPath).TargetPath
    } catch {
        return @{ Ours = $false; Reason = 'cible illisible' }
    }
    if ([string]::IsNullOrWhiteSpace($target)) {
        return @{ Ours = $false; Reason = 'sans cible lisible' }
    }
    $targetExpanded =
        [System.Environment]::ExpandEnvironmentVariables($target)
    if (-not [System.IO.Path]::IsPathRooted($targetExpanded)) {
        return @{ Ours = $false; Reason = 'cible relative rejetee' }
    }
    try {
        $targetFull = [System.IO.Path]::GetFullPath($targetExpanded)
    } catch {
        return @{ Ours = $false; Reason = 'cible illisible' }
    }
    $exeFull = [System.IO.Path]::GetFullPath($ExeDest)
    if ($targetFull -ine $exeFull) {
        return @{ Ours = $false;
                  Reason = "cible etrangere ($targetFull)" }
    }
    return @{ Ours = $true; Reason = 'cible exacte installee' }
}

function Test-RegistryValueExact($Item, [string]$Name,
        [string[]]$AllowedValues) {
    if (@($Item.GetValueNames()) -notcontains $Name) {
        return $false
    }
    return ($Item.GetValueKind($Name) -eq
            [Microsoft.Win32.RegistryValueKind]::String -and
        [string]$Item.GetValue($Name) -in $AllowedValues)
}

function Test-ProgIdOurs($Family) {
    # Inventaire exact du ProgID ecrit par install.ps1 :
    # description, icone, FriendlyAppName et commande
    # exacte vers l'executable installe (commande
    # requise : sans elle, rien ne prouve que la cle est
    # a nous), aucune valeur/sous-cle inconnue. Sinon
    # conservee et signalee, jamais supprimee en aveugle.
    $key = "HKCU:\Software\Classes\$($Family.ProgId)"
    if (-not (Test-Path $key)) { return $false }
    try {
        $expectedCommand = '"' + $ExeDest + '" "%1"'
        $expectedIcons = @(
            ('"' + (Join-Path $InstallDir 'panda.ico') + '",0'),
            ('"' + $ExeDest + '",0'))
        $root = Get-Item $key
        foreach ($name in @($root.GetSubKeyNames())) {
            if ($name -notin @('DefaultIcon', 'shell')) {
                return $false
            }
        }
        foreach ($name in @($root.GetValueNames())) {
            if ($name -ne '') { return $false }
        }
        if (@($root.GetValueNames()) -contains '' -and
                -not (Test-RegistryValueExact $root '' `
                    @($Family.Desc))) { return $false }
        if (Test-Path "$key\DefaultIcon") {
            $icon = Get-Item "$key\DefaultIcon"
            if (@($icon.GetSubKeyNames()).Count -gt 0) {
                return $false
            }
            foreach ($name in @($icon.GetValueNames())) {
                if ($name -ne '') { return $false }
            }
            if (@($icon.GetValueNames()) -contains '' -and
                    -not (Test-RegistryValueExact $icon '' `
                        $expectedIcons)) { return $false }
        }
        if (Test-Path "$key\shell") {
            $shell = Get-Item "$key\shell"
            foreach ($name in @($shell.GetSubKeyNames())) {
                if ($name -ne 'open') { return $false }
            }
            if (@($shell.GetValueNames()).Count -gt 0) {
                return $false
            }
        }
        if (Test-Path "$key\shell\open") {
            $open = Get-Item "$key\shell\open"
            foreach ($name in @($open.GetSubKeyNames())) {
                if ($name -ne 'command') { return $false }
            }
            foreach ($name in @($open.GetValueNames())) {
                if ($name -ne 'FriendlyAppName') { return $false }
            }
            if (@($open.GetValueNames()) -contains
                    'FriendlyAppName' -and
                    -not (Test-RegistryValueExact $open `
                        'FriendlyAppName' @('Pandia'))) {
                return $false
            }
        }
        if (-not (Test-Path "$key\shell\open\command")) {
            return $false
        }
        $command = Get-Item "$key\shell\open\command"
        if (@($command.GetSubKeyNames()).Count -gt 0) {
            return $false
        }
        foreach ($name in @($command.GetValueNames())) {
            if ($name -ne '') { return $false }
        }
        return (Test-RegistryValueExact $command '' `
            @($expectedCommand))
    } catch {
        return $false
    }
}

function Test-CapabilitiesOurs {
    # Inventaire exact de HKCU\Software\PandiaNeuf ecrit
    # par install.ps1 (capacites seulement) :
    # ApplicationName exact requis, description exacte si
    # presente, FileAssociations limitee aux extensions
    # connues pointant vers le bon ProgID, aucune
    # valeur/sous-cle inconnue. Sinon conservee et
    # signalee, jamais supprimee recursivement en aveugle.
    $rootKey = "HKCU:\Software\$AppName"
    $capsKey = "$rootKey\Capabilities"
    if (-not (Test-Path $capsKey)) { return $false }
    try {
        $root = Get-Item $rootKey
        foreach ($name in @($root.GetSubKeyNames())) {
            if ($name -ne 'Capabilities') { return $false }
        }
        if (@($root.GetValueNames()).Count -gt 0) { return $false }
        $caps = Get-Item $capsKey
        foreach ($name in @($caps.GetSubKeyNames())) {
            if ($name -ne 'FileAssociations') { return $false }
        }
        foreach ($name in @($caps.GetValueNames())) {
            if ($name -notin @('ApplicationName',
                    'ApplicationDescription')) { return $false }
        }
        if (-not (Test-RegistryValueExact $caps `
                'ApplicationName' @('Pandia'))) { return $false }
        if (@($caps.GetValueNames()) -contains
                'ApplicationDescription' -and
                -not (Test-RegistryValueExact $caps `
                    'ApplicationDescription' `
                    @('Lecteur multimedia Pandia'))) {
            return $false
        }
        if (Test-Path "$capsKey\FileAssociations") {
            $assoc = Get-Item "$capsKey\FileAssociations"
            if (@($assoc.GetSubKeyNames()).Count -gt 0) {
                return $false
            }
            foreach ($name in @($assoc.GetValueNames())) {
                $family = $AssociationFamilies |
                    Where-Object { $name -in $_.Exts } |
                    Select-Object -First 1
                if ($null -eq $family -or
                        -not (Test-RegistryValueExact $assoc `
                            $name @($family.ProgId))) {
                    return $false
                }
            }
        }
        return $true
    } catch {
        return $false
    }
}

function Test-RegisteredApplicationsOurs {
    # Notre valeur seulement (cle partagee) : type String
    # et chemin de capacites exact, sinon etrangere.
    $regApps = 'HKCU:\Software\RegisteredApplications'
    if (-not (Test-Path $regApps)) { return $false }
    try {
        $item = Get-Item $regApps
        return (Test-RegistryValueExact $item $AppName `
            @("Software\$AppName\Capabilities"))
    } catch {
        return $false
    }
}

# Inventaire avant plan (dry-run compris) : ce qui est
# exactement a nous sera retire, tout le reste est
# conserve et signale nommement, jamais en silence.
$conserved = @()
$shortcutsToRemove = @()
foreach ($candidate in $shortcutCandidates) {
    $verdict = Get-ShortcutVerdict $candidate
    if ($verdict.Ours) {
        $shortcutsToRemove += $candidate
    } else {
        $conserved += "raccourci $candidate ($($verdict.Reason))"
    }
}
$registryKeys = @()
$registeredAppToRemove = $false
if (-not $KeepAssociations) {
    foreach ($family in $AssociationFamilies) {
        $key = "HKCU:\Software\Classes\$($family.ProgId)"
        if (Test-Path $key) {
            if (Test-ProgIdOurs $family) {
                $registryKeys += $key
            } else {
                $conserved += "cle $key (inventaire pas exactement le notre)"
            }
        }
    }
    if (Test-Path $ApplicationsKey) {
        if (Test-ApplicationsKeyOurs) {
            $registryKeys += $ApplicationsKey
        } else {
            $conserved += "cle $ApplicationsKey (elle n'est pas exactement la notre : commande/icone/nom/types verifies)"
        }
    }
    if (Test-Path "HKCU:\Software\$AppName") {
        if (Test-CapabilitiesOurs) {
            $registryKeys += "HKCU:\Software\$AppName"
        } else {
            $conserved += "cle HKCU:\Software\$AppName (capacites pas exactement les notres)"
        }
    }
    $regApps = 'HKCU:\Software\RegisteredApplications'
    if ((Test-Path $regApps) -and
            @((Get-Item $regApps).GetValueNames()) -contains
                $AppName) {
        if (Test-RegisteredApplicationsOurs) {
            $registeredAppToRemove = $true
        } else {
            $conserved += "valeur $AppName de $regApps (ne vise pas nos capacites)"
        }
    }
}

# Entree Applications installees : retiree seulement si nom,
# dossier et commande complete concordent exactement, types
# registre compris. Partielle ou etrangere = laissee intacte.
function Test-InstalledAppEntryOurs {
    if (-not (Test-Path $UninstallKey)) { return $false }
    $entry = Get-Item $UninstallKey
    if (@($entry.GetSubKeyNames()).Count -gt 0) { return $false }
    $knownValues = @('DisplayName', 'DisplayVersion',
        'InstallLocation', 'DisplayIcon', 'UninstallString',
        'QuietUninstallString', 'Comments', 'InstallDate',
        'EstimatedSize', 'VersionMajor', 'VersionMinor',
        'NoModify', 'NoRepair')
    foreach ($valueName in $entry.GetValueNames()) {
        if ($valueName -notin $knownValues) { return $false }
    }
    foreach ($name in @('DisplayName', 'InstallLocation',
            'UninstallString', 'QuietUninstallString')) {
        if ($entry.GetValueNames() -notcontains $name -or
                $entry.GetValueKind($name) -ne
                    [Microsoft.Win32.RegistryValueKind]::String) {
            return $false
        }
    }
    if ($entry.GetValue('DisplayName') -notin @($AppName, 'Pandia')) {
        return $false
    }
    $location = [string]$entry.GetValue('InstallLocation')
    if (-not [System.IO.Path]::IsPathRooted($location) -or
            [System.IO.Path]::GetFullPath($location).TrimEnd('\') -ine
                $InstallDir.TrimEnd('\')) {
        return $false
    }
    $powershell = Join-Path $env:SystemRoot `
        'System32\WindowsPowerShell\v1.0\powershell.exe'
    if (-not (Test-Path -LiteralPath $powershell -PathType Leaf)) {
        return $false
    }
    $script = Join-Path $InstallDir 'uninstall.ps1'
    $command = '"' + $powershell +
        '" -NoProfile -ExecutionPolicy Bypass -File "' +
        $script + '" -Apply'
    return ([string]$entry.GetValue('UninstallString') -ieq $command -and
        [string]$entry.GetValue('QuietUninstallString') -ieq "$command -Yes")
}
$installedAppKeyToRemove = $null
if (Test-Path $UninstallKey) {
    if (Test-InstalledAppEntryOurs) {
        $installedAppKeyToRemove = $UninstallKey
    } else {
        Write-Warning "Cle $UninstallKey laissee : elle ne pointe plus vers notre installation."
    }
}

$running = Get-Process -Name 'PandiaNeuf', 'pandia-neuf' -ErrorAction SilentlyContinue |
    Where-Object {
        try { $_.Path -and $_.Path.StartsWith($InstallDir.TrimEnd('\') + '\', [System.StringComparison]::OrdinalIgnoreCase) }
        catch { $false }
    }
if ($running) {
    if ($Apply) {
        throw 'PandiaNeuf tourne depuis le dossier vise : fermez-le puis relancez. Aucun processus arrete par ce script.'
    }
    Write-Warning 'PandiaNeuf tourne depuis le dossier vise : a fermer avant un -Apply.'
}

# --- Plan affiche -----------------------------------------------------

Write-Host "Desinstallation $AppName"
Write-Host "  Dossier : $InstallDir"
foreach ($shortcut in $shortcutsToRemove) {
    Write-Step "Retirer le raccourci $shortcut (cible exacte verifiee : $ExeDest)"
}
foreach ($key in $registryKeys) {
    Write-Step "Retirer la cle $key (inventaire exactement le notre, verifie)"
}
if ($registeredAppToRemove) {
    Write-Step "Retirer la valeur $AppName de HKCU:\Software\RegisteredApplications (vise exactement nos capacites, verifie)"
}
if ($KeepAssociations) {
    Write-Host '  Associations conservees a la demande (-KeepAssociations) : ProgID, capacites, RegisteredApplications et cle Applications intouches.'
}
foreach ($item in $conserved) {
    Write-Warning "Conserve (pas exactement a nous, jamais retire) : $item"
}
if ($installedAppKeyToRemove) {
    Write-Step "Retirer l'entree Applications installees $installedAppKeyToRemove"
}
foreach ($name in $filesToRemove) {
    $path = Join-Path $InstallDir $name
    if (Test-Path -LiteralPath $path -PathType Leaf) {
        Write-Step "Supprimer $path"
    }
}
foreach ($dir in $updateDirs) {
    Write-Step "Supprimer le dossier de mise a jour $dir (fichiers verifies un a un)"
}
Write-Step "Retirer $InstallDir seulement s'il ne reste aucun fichier inconnu"
if ($PurgeData) {
    Write-Step "PURGE demandee : supprimer aussi les donnees $DataDir"
} else {
    Write-Host "  Donnees conservees : $DataDir (-PurgeData pour les supprimer aussi)."
}

if ($DryRun) {
    Write-Host 'Dry-run termine : rien n''a ete modifie. Relancer avec -Apply pour desinstaller.'
    return
}

if (-not (Confirm-Action "Desinstaller $AppName de $InstallDir ?")) {
    Write-Host 'Annule : rien n''a ete modifie.'
    return
}
if ($PurgeData -and -not $Yes) {
    $typed = Read-Host "Purge des donnees $DataDir : taper SUPPRIMER pour confirmer"
    if ($typed -cne 'SUPPRIMER') {
        throw 'Purge non confirmee : desinstallation annulee, rien modifie.'
    }
}

# --- Application ------------------------------------------------------

foreach ($shortcut in $shortcutsToRemove) {
    # Reverifier immediatement avant retrait : la cible a
    # pu changer pendant la confirmation.
    $verdict = Get-ShortcutVerdict $shortcut
    if (-not $verdict.Ours) {
        Write-Warning "Raccourci conserve ($($verdict.Reason), change pendant la confirmation ?) : $shortcut"
        continue
    }
    Remove-Item -LiteralPath $shortcut -Force
    Write-Host "Raccourci retire : $shortcut"
}

if ($installedAppKeyToRemove) {
    # Reverifier immediatement avant suppression : la cle a pu
    # etre remplacee pendant la confirmation.
    if (Test-InstalledAppEntryOurs) {
        Remove-Item -Path $installedAppKeyToRemove -Recurse -Force `
            -ErrorAction Stop
        Write-Host "Entree Applications installees retiree : $installedAppKeyToRemove"
    } else {
        Write-Warning "Cle $installedAppKeyToRemove laissee : elle a change pendant la confirmation."
    }
}
foreach ($key in $registryKeys) {
    if ($key -notlike 'HKCU:\Software\*') {
        throw "Refus : cle inattendue '$key'."
    }
    # Reverifier l'inventaire exact immediatement avant
    # retrait, chaque cle selon sa regle de propriete.
    $stillOurs = $false
    if ($key -eq $ApplicationsKey) {
        $stillOurs = Test-ApplicationsKeyOurs
    } elseif ($key -eq "HKCU:\Software\$AppName") {
        $stillOurs = Test-CapabilitiesOurs
    } else {
        foreach ($family in $AssociationFamilies) {
            if ($key -eq
                    "HKCU:\Software\Classes\$($family.ProgId)") {
                $stillOurs = Test-ProgIdOurs $family
            }
        }
    }
    if (-not $stillOurs) {
        Write-Warning "Cle $key conservee : elle a change pendant la confirmation (inventaire plus exactement le notre)."
        continue
    }
    Remove-Item -Path $key -Recurse -Force
    Write-Host "Cle retiree : $key"
}
if ($registeredAppToRemove) {
    $regApps = 'HKCU:\Software\RegisteredApplications'
    if (Test-RegisteredApplicationsOurs) {
        Remove-ItemProperty -Path $regApps -Name $AppName -Force
        Write-Host "Valeur $AppName retiree de RegisteredApplications."
    } else {
        Write-Warning "Valeur $AppName de $regApps conservee : elle a change pendant la confirmation."
    }
}

foreach ($dir in $updateDirs) {
    $safeDir = Assert-InsideDir $dir $InstallDir
    Assert-NotReparsePoint $safeDir
    # Fichiers seulement, un a un ; sous-dossier inconnu = on garde.
    $children = Get-ChildItem -LiteralPath $safeDir -Force
    $subDirs = $children | Where-Object { $_.PSIsContainer }
    if ($subDirs) {
        Write-Warning "Dossier garde (sous-dossiers inconnus) : $safeDir"
        continue
    }
    foreach ($child in $children) {
        $safeChild = Assert-InsideDir $child.FullName $InstallDir
        Assert-NotReparsePoint $safeChild
        Remove-Item -LiteralPath $safeChild -Force
    }
    Remove-Item -LiteralPath $safeDir -Force
    Write-Host "Dossier de mise a jour supprime : $safeDir"
}

foreach ($name in $filesToRemove) {
    $path = Assert-InsideDir (Join-Path $InstallDir $name) $InstallDir
    if (Test-Path -LiteralPath $path -PathType Leaf) {
        Assert-NotReparsePoint $path
        # Le script en cours d'execution depuis le dossier vise ne
        # peut pas se supprimer lui-meme proprement : on le signale
        # au lieu d'echouer toute la desinstallation.
        try {
            Remove-Item -LiteralPath $path -Force
            Write-Host "Supprime : $path"
        } catch {
            Write-Warning "Non supprime (en cours d'utilisation ?) : $path"
        }
    }
}

if (Test-Path -LiteralPath $InstallDir -PathType Container) {
    $remaining = @(Get-ChildItem -LiteralPath $InstallDir -Force)
    if ($remaining.Count -eq 0) {
        Remove-Item -LiteralPath $InstallDir -Force
        Write-Host "Dossier supprime : $InstallDir"
    } else {
        Write-Warning "Dossier laisse en place, fichiers inconnus presents : $InstallDir"
        $remaining | ForEach-Object { Write-Warning "  reste : $($_.FullName)" }
    }
}

if ($PurgeData -and (Test-Path -LiteralPath $DataDir -PathType Container)) {
    # Derniere verification avant suppression recursive : chemin
    # exact deja affirme, pas un lien, bien sous %APPDATA%.
    $safeData = Assert-InsideDir $DataDir $env:APPDATA
    Assert-NotReparsePoint $safeData
    Remove-Item -LiteralPath $safeData -Recurse -Force
    Write-Host "Donnees supprimees : $safeData"
}

Write-Host 'Desinstallation terminee.'
