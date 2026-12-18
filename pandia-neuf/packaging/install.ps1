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
        'README.md', 'VERSION.txt')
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
if (Test-Path -LiteralPath $uninstallSource -PathType Leaf) {
    $copies += @{ Source = $uninstallSource; Dest = 'uninstall.ps1'; Required = $false }
}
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
if (-not (Test-Path -LiteralPath $iconDest -PathType Leaf) -and $null -ne $iconB64Source) {
    $payload = (Get-Content -LiteralPath $iconB64Source |
        ForEach-Object { $_.Trim() } |
        Where-Object { $_ -ne '' -and -not $_.StartsWith('#') }) -join ''
    $iconBytes = [Convert]::FromBase64String($payload)
    if ($iconBytes.Length -le 6 -or $iconBytes[0] -ne 0 -or $iconBytes[1] -ne 0 -or
        $iconBytes[2] -ne 1 -or $iconBytes[3] -ne 0) {
        throw "$IconB64Name ne decode pas en ICO valide. Rien d'autre modifie."
    }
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
Write-Host "Installation terminee : $exeDest"
