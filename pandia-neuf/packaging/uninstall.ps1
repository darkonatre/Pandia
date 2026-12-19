<#
.SYNOPSIS
    Desinstalle PandiaNeuf proprement, pour l'utilisateur courant.

.DESCRIPTION
    Script prudent, en ASCII volontairement (encodage PowerShell 5.1) :
    - SANS -Apply : dry-run, il affiche ce qui serait retire et ne
      touche a rien.
    - AVEC -Apply : demande confirmation (sauf -Yes), puis retire
      uniquement : les raccourcis PandiaNeuf.lnk (Bureau + Menu
      demarrer), les cles HKCU creees par install.ps1 si elles
      pointent encore vers notre executable, et les fichiers connus
      (liste blanche + manifeste) dans
      %LOCALAPPDATA%\Programs\PandiaNeuf.
    - Aucune suppression hors du dossier PandiaNeuf : chaque cible
      est verifiee une a une, les liens (reparse points) sont
      refuses, un dossier contenant des fichiers inconnus est
      laisse en place avec un avertissement.
    - Donnees utilisateur (%APPDATA%\PandiaNeuf : reglages,
      historique) conservees par defaut. -PurgeData les supprime,
      avec une confirmation tapee supplementaire.
    - N'arrete aucun processus : si PandiaNeuf tourne depuis le
      dossier vise, il refuse et demande de le fermer.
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
    [switch]$KeepAssociations
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

$AppName = 'PandiaNeuf'
$ExeName = 'PandiaNeuf.exe'
$UninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\PandiaNeuf'

# Fichiers connus pouvant etre retires du dossier d'installation.
# Tout autre fichier present bloque le retrait du dossier (il est
# laisse en place), jamais supprime en silence.
$KnownFiles = @($ExeName, 'libmpv-2.dll', 'panda.ico', 'panda.png',
    'uninstall.ps1', 'update.ps1', 'install-manifest.txt',
    'LICENCES.txt')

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
$InstallDir = Assert-ExactDir `
    (Join-Path $env:LOCALAPPDATA 'Programs\PandiaNeuf') `
    $env:LOCALAPPDATA 'Programs\PandiaNeuf'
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
$shortcuts = @()
foreach ($dir in @($desktopDir, $programsDir)) {
    if ($dir) {
        $candidate = Join-Path $dir 'PandiaNeuf.lnk'
        if (Test-Path -LiteralPath $candidate -PathType Leaf) {
            $shortcuts += $candidate
        }
    }
}

# Cles HKCU a retirer, seulement si elles pointent encore vers
# notre executable (sinon elles ne nous appartiennent plus).
$registryKeys = @()
if (-not $KeepAssociations) {
    foreach ($progId in @('PandiaNeuf.Video', 'PandiaNeuf.Audio', 'PandiaNeuf.Playlist')) {
        $key = "HKCU:\Software\Classes\$progId"
        $commandKey = "$key\shell\open\command"
        if (Test-Path $commandKey) {
            $command = (Get-Item $commandKey).GetValue('')
            if ($command -and $command.IndexOf($ExeDest, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) {
                $registryKeys += $key
            } else {
                Write-Warning "Cle $key laissee : elle ne pointe plus vers $ExeDest."
            }
        }
    }
    $appKey = "HKCU:\Software\Classes\Applications\$ExeName"
    if (Test-Path "$appKey\shell\open\command") {
        $command = (Get-Item "$appKey\shell\open\command").GetValue('')
        if ($command -and $command.IndexOf($ExeDest, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) {
            $registryKeys += $appKey
        }
    }
    if (Test-Path "HKCU:\Software\$AppName") {
        $registryKeys += "HKCU:\Software\$AppName"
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
foreach ($shortcut in $shortcuts) { Write-Step "Retirer le raccourci $shortcut" }
foreach ($key in $registryKeys) { Write-Step "Retirer la cle $key" }
if ($installedAppKeyToRemove) {
    Write-Step "Retirer l'entree Applications installees $installedAppKeyToRemove"
}
if (-not $KeepAssociations) {
    Write-Step "Retirer la valeur $AppName de HKCU:\Software\RegisteredApplications (si elle vise nos capacites)"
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

foreach ($shortcut in $shortcuts) {
    if ((Split-Path -Leaf $shortcut) -ine 'PandiaNeuf.lnk') {
        throw "Refus : raccourci inattendu '$shortcut'."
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
    Remove-Item -Path $key -Recurse -Force
    Write-Host "Cle retiree : $key"
}
if (-not $KeepAssociations) {
    $regApps = 'HKCU:\Software\RegisteredApplications'
    if (Test-Path $regApps) {
        $value = (Get-Item $regApps).GetValue($AppName)
        if ($value -eq "Software\$AppName\Capabilities") {
            Remove-ItemProperty -Path $regApps -Name $AppName -Force
            Write-Host "Valeur $AppName retiree de RegisteredApplications."
        }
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
