<#
.SYNOPSIS
    Assemble un paquet PandiaNeuf distribuable (dossier + ZIP optionnel).

.DESCRIPTION
    Script prudent, en ASCII volontairement (encodage PowerShell 5.1) :
    - SANS -Apply : dry-run, affiche le plan et ne touche a rien.
    - AVEC -Apply : copie une liste blanche fermee dans un dossier de
      sortie NOUVEAU ou vide (jamais d'ecrasement, jamais de
      suppression) : PandiaNeuf.exe, libmpv-2.dll, install.ps1,
      uninstall.ps1, update.ps1, LICENCES.txt, NOTICES-TIERS.txt,
      NOTES-VERSION.txt, panda.ico.b64.txt,
      README.md.
    - Ecrit VERSION.txt et SHA256SUMS.txt (empreintes de chaque
      fichier du paquet, sauf SHA256SUMS.txt lui-meme).
    - Avec -Portable : ajoute portable.txt (marqueur valide du
      mode portable, empreinte incluse) ; le paquet se lance
      alors tel quel apres extraction, donnees a cote de
      l'executable, sans installation ni profil Windows.
    - Avec -Zip : cree aussi <OutDir>.zip a cote du dossier, refuse
      s'il existe deja.
    - Avec -Setup -SetupExePath <pandia-setup.exe> : cree aussi
      Pandia-Setup-<Version>.exe a cote du dossier, fichier unique
      double-clic (souche Rust legere setup/ + charge utile du
      paquet annexee, pied magie PANDIA-SETUP-V1 + longueur +
      SHA-256 de la charge utile, verifiee par la souche avant
      toute extraction). Refuse d'ecraser, refuse -Portable.
    - Binaires verifies en flux (PE AMD64 PE32+, sections bornees,
      jamais charges entiers en memoire), version embarquee exacte
      preversion comprise, Setup produit relu et verifie en entier
      (souche, entrees, empreintes, pied) avant d'etre mis en place.
    - Echec en cours d'assemblage : aucun artefact partiel laisse
      (dossier/ZIP/Setup crees par ce lancement retires, rien
      de preexistant touche).
    - Aucun droit administrateur, aucun acces reseau, aucun registre.
    Le paquet obtenu s'installe ensuite avec install.ps1 -Apply.

.EXAMPLE
    .\package.ps1 -ExePath ..\target\release\pandia-neuf.exe -DllPath .\libmpv-2.dll -Version 0.1.0
    Affiche le plan (dry-run), ne modifie rien.

.EXAMPLE
    .\package.ps1 -Apply -Zip -ExePath ..\target\release\pandia-neuf.exe -DllPath .\libmpv-2.dll -Version 0.1.0
    Assemble le dossier PandiaNeuf-0.1.0 et son ZIP.

.EXAMPLE
    .\package.ps1 -Apply -Zip -Portable -ExePath ..\target\release\pandia-neuf.exe -DllPath .\libmpv-2.dll -Version 0.1.0
    Assemble PandiaNeuf-0.1.0-portable : extraire et lancer
    PandiaNeuf.exe, aucune installation.
#>
[CmdletBinding(SupportsShouldProcess = $true, ConfirmImpact = 'Medium')]
param(
    [switch]$Apply,
    [switch]$Yes,
    [switch]$Zip,
    [switch]$Portable,
    # Fichier unique Pandia-Setup-<Version>.exe (voir ci-dessus).
    [switch]$Setup,
    # Souche pandia-setup.exe construite (setup/, cargo build
    # --release), obligatoire avec -Setup.
    [string]$SetupExePath = '',
    # Executable release construit (pandia-neuf.exe).
    [Parameter(Mandatory = $true)][string]$ExePath,
    # libmpv-2.dll a embarquer a cote de l'executable.
    [Parameter(Mandatory = $true)][string]$DllPath,
    # Version semver du paquet (ex. 0.1.0), ecrite dans VERSION.txt.
    [Parameter(Mandatory = $true)][string]$Version,
    # Dossier de sortie ; defaut : PandiaNeuf-<Version> a cote du script.
    [string]$OutDir = ''
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Semver strict : pas de zero de tete, preversion et build
# valides identifiant par identifiant (0.1.0-beta.01 refuse).
if ($Version -notmatch '^(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)(-(0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*)(\.(0|[1-9][0-9]*|[0-9]*[A-Za-z-][0-9A-Za-z-]*))*)?(\+[0-9A-Za-z-]+(\.[0-9A-Za-z-]+)*)?$') {
    throw "Version invalide (semver attendu) : $Version"
}
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $OutDir) {
    $suffix = if ($Portable) { '-portable' } else { '' }
    $OutDir = Join-Path $ScriptDir "PandiaNeuf-$Version$suffix"
}
$OutFull = [System.IO.Path]::GetFullPath($OutDir)
$ZipPath = "$OutFull.zip"
$SetupPath = Join-Path (Split-Path -Parent $OutFull) "Pandia-Setup-$Version.exe"
if ($Setup -and $Portable) {
    throw 'Setup et Portable sont incompatibles : le Setup installe, le portable ne s''installe pas.'
}
if ($Setup -and -not $SetupExePath) {
    throw 'Setup exige -SetupExePath (souche pandia-setup.exe construite depuis setup/).'
}
if (-not $Setup -and $SetupExePath) {
    throw '-SetupExePath sans -Setup : rien a generer, refus propre.'
}
if ($Setup -and -not (Test-Path -LiteralPath $SetupExePath -PathType Leaf)) {
    throw "Souche Setup absente : $SetupExePath"
}

# Liste blanche fermee : source -> nom dans le paquet.
$Files = @(
    @{ Source = $ExePath;                              Dest = 'PandiaNeuf.exe' },
    @{ Source = $DllPath;                              Dest = 'libmpv-2.dll' },
    @{ Source = (Join-Path $ScriptDir 'install.ps1');   Dest = 'install.ps1' },
    @{ Source = (Join-Path $ScriptDir 'uninstall.ps1'); Dest = 'uninstall.ps1' },
    @{ Source = (Join-Path $ScriptDir 'update.ps1');    Dest = 'update.ps1' },
    @{ Source = (Join-Path $ScriptDir 'LICENCES.txt');  Dest = 'LICENCES.txt' },
    @{ Source = (Join-Path $ScriptDir 'NOTICES-TIERS.txt'); Dest = 'NOTICES-TIERS.txt' },
    @{ Source = (Join-Path $ScriptDir 'NOTES-VERSION.txt'); Dest = 'NOTES-VERSION.txt' },
    @{ Source = (Join-Path $ScriptDir 'panda.ico.b64.txt'); Dest = 'panda.ico.b64.txt' },
    @{ Source = (Join-Path $ScriptDir 'README.md');     Dest = 'README.md' }
)

foreach ($f in $Files) {
    if (-not (Test-Path -LiteralPath $f.Source -PathType Leaf)) {
        throw "Fichier source absent : $($f.Source)"
    }
    if ((Get-Item -LiteralPath $f.Source).Length -le 0) {
        throw "Fichier source vide : $($f.Source)"
    }
}
# Aucun lien (reparse point) dans les sources : le paquet ne doit
# contenir que de vrais fichiers, jamais un raccourci deguise.
foreach ($f in $Files) {
    $item = Get-Item -LiteralPath $f.Source -Force
    if ($item.Attributes -band [System.IO.FileAttributes]::ReparsePoint) {
        throw "Lien refuse dans le paquet : $($f.Source)"
    }
}
# Executable, DLL et souche doivent etre de vrais binaires
# Windows PE AMD64 (PE32+) aux sections bornees dans le
# fichier, jamais un fichier texte renomme, jamais une autre
# architecture embarquee par erreur. Lecture en flux borne :
# libmpv (~123 Mo) n'est jamais charge en memoire pour ca.
function Read-ExactBytes($Stream, [int]$Count) {
    $buffer = New-Object byte[] $Count
    $offset = 0
    while ($offset -lt $Count) {
        $read = $Stream.Read($buffer, $offset, $Count - $offset)
        if ($read -le 0) { throw 'lecture tronquee' }
        $offset += $read
    }
    return ,$buffer
}
function Assert-PeAmd64([string]$Path, [bool]$ExpectDll) {
    $stream = [System.IO.File]::OpenRead($Path)
    try {
        $length = $stream.Length
        if ($length -lt 0x40) {
            throw "Binaire Windows invalide (trop court) : $Path"
        }
        $dos = Read-ExactBytes $stream 0x40
        if ($dos[0] -ne 0x4D -or $dos[1] -ne 0x5A) {
            throw "Binaire Windows invalide (en-tete MZ absent) : $Path"
        }
        $pe = [System.BitConverter]::ToInt32($dos, 0x3C)
        if ($pe -lt 0x40 -or $pe -gt 16777216 -or ($pe + 24) -gt $length) {
            throw "Binaire Windows invalide (offset PE hors fichier) : $Path"
        }
        $stream.Seek($pe, [System.IO.SeekOrigin]::Begin) | Out-Null
        $coff = Read-ExactBytes $stream 24
        if ($coff[0] -ne 0x50 -or $coff[1] -ne 0x45 -or
            $coff[2] -ne 0 -or $coff[3] -ne 0) {
            throw "Binaire Windows invalide (signature PE absente) : $Path"
        }
        $machine = [System.BitConverter]::ToUInt16($coff, 4)
        if ($machine -ne 0x8664) {
            throw ("Binaire Windows refuse (architecture {0:X4}, AMD64 8664 attendu) : $Path" -f $machine)
        }
        $sections = [System.BitConverter]::ToUInt16($coff, 6)
        $optionalSize = [System.BitConverter]::ToUInt16($coff, 20)
        $characteristics = [System.BitConverter]::ToUInt16($coff, 22)
        if ($sections -lt 1 -or $sections -gt 96 -or $optionalSize -lt 64) {
            throw "Binaire Windows invalide (sections/en-tete optionnel) : $Path"
        }
        if (-not ($characteristics -band 0x0002)) {
            throw "Binaire Windows invalide (non executable) : $Path"
        }
        $isDll = [bool]($characteristics -band 0x2000)
        if ($isDll -ne $ExpectDll) {
            throw "Binaire Windows refuse (DLL/executable inverse) : $Path"
        }
        $optional = Read-ExactBytes $stream $optionalSize
        $magic = [System.BitConverter]::ToUInt16($optional, 0)
        if ($magic -ne 0x20B) {
            throw "Binaire Windows refuse (PE32+ attendu) : $Path"
        }
        $sizeOfImage = [System.BitConverter]::ToUInt32($optional, 56)
        if ($sizeOfImage -eq 0) {
            throw "Binaire Windows invalide (SizeOfImage nul) : $Path"
        }
        $tableEnd = [int64]$pe + 24 + $optionalSize + (40 * $sections)
        if ($tableEnd -gt $length) {
            throw "Binaire Windows invalide (table des sections hors fichier) : $Path"
        }
        for ($i = 0; $i -lt $sections; $i++) {
            $section = Read-ExactBytes $stream 40
            $rawSize = [System.BitConverter]::ToUInt32($section, 16)
            $rawPtr = [System.BitConverter]::ToUInt32($section, 20)
            if ($rawSize -gt 0 -and
                (([int64]$rawPtr + $rawSize) -gt $length -or $rawPtr -lt $tableEnd)) {
                throw "Binaire Windows invalide (section $i hors fichier) : $Path"
            }
        }
    } finally { $stream.Dispose() }
}
Assert-PeAmd64 $ExePath $false
Assert-PeAmd64 $DllPath $true
if ($Setup) { Assert-PeAmd64 $SetupExePath $false }
if ((Test-Path -LiteralPath $OutFull) -and
    @(Get-ChildItem -LiteralPath $OutFull -Force).Count -gt 0) {
    throw "Dossier de sortie non vide, refus d'ecraser : $OutFull"
}
if ($Zip -and (Test-Path -LiteralPath $ZipPath)) {
    throw "ZIP deja present, refus d'ecraser : $ZipPath"
}
if ($Setup) {
    $stubItem = Get-Item -LiteralPath $SetupExePath -Force
    if ($stubItem.Length -le 0 -or
        ($stubItem.Attributes -band [System.IO.FileAttributes]::ReparsePoint)) {
        throw "Souche Setup invalide (vide ou lien) : $SetupExePath"
    }
    if (Test-Path -LiteralPath $SetupPath) {
        throw "Setup deja present, refus d'ecraser : $SetupPath"
    }
    # Une souche portant deja une charge utile (ancien Setup
    # reutilise par erreur) est refusee : pied magie en fin de
    # fichier, format setup/src/lib.rs.
    $magic = [System.Text.Encoding]::ASCII.GetBytes("PANDIA-SETUP-V1`0")
    $stubStream = [System.IO.File]::OpenRead($SetupExePath)
    try {
        if ($stubStream.Length -ge 56) {
            $stubStream.Seek(-56, [System.IO.SeekOrigin]::End) | Out-Null
            $tail = Read-ExactBytes $stubStream 56
            $alreadyPayload = $true
            for ($i = 0; $i -lt 16; $i++) {
                if ($tail[$i] -ne $magic[$i]) { $alreadyPayload = $false }
            }
            if ($alreadyPayload) {
                throw 'Souche Setup portant deja une charge utile : reconstruire setup/ proprement.'
            }
        }
    } finally { $stubStream.Dispose() }
}


function Assert-ExeVersionMatches([string]$Exe, [string]$ExpectedVersion) {
    # Une seule version de verite, exacte preversion comprise :
    # celle embarquee dans l'exe (ProductVersion depuis
    # CARGO_PKG_VERSION) doit etre exactement la version du
    # paquet. Une souche 0.1.0-beta.1 ne porte pas un paquet
    # 0.1.0, et reciproquement. Repli FileVersion X.Y.Z.0
    # accepte seulement pour une version finale sans build.
    $info = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($Exe)
    $embedded = $info.ProductVersion
    if (-not $embedded) { $embedded = $info.FileVersion }
    if (-not $embedded) {
        throw "Version embarquee illisible dans $Exe : paquet refuse, rien modifie."
    }
    $embedded = $embedded.Trim()
    if ($embedded -ceq $ExpectedVersion) { return }
    if ($ExpectedVersion -notmatch '[-+]' -and
        $embedded -match '^([0-9]+\.[0-9]+\.[0-9]+)(\.0)?$' -and
        $Matches[1] -eq $ExpectedVersion) { return }
    throw "Version du paquet ($ExpectedVersion) differente de la version embarquee exacte dans l'executable ($embedded) : paquet refuse, rien modifie."
}

Assert-ExeVersionMatches $ExePath $Version
if ($Setup) { Assert-ExeVersionMatches $SetupExePath $Version }
# Notes de version : en-tete exacte de la version du paquet,
# sinon le bandeau refuserait de les montrer ; paquet refuse
# des l'assemblage plutot que notes muettes.
$notesFirst = Get-Content -LiteralPath (Join-Path $ScriptDir 'NOTES-VERSION.txt') -TotalCount 1
if (-not $notesFirst -or $notesFirst.Trim() -cne "PandiaNeuf $Version") {
    throw "NOTES-VERSION.txt : premiere ligne 'PandiaNeuf $Version' attendue, trouvee '$notesFirst'. Paquet refuse, rien modifie."
}
if ((Get-Item -LiteralPath (Join-Path $ScriptDir 'NOTES-VERSION.txt')).Length -gt 8192) {
    throw 'NOTES-VERSION.txt trop gros (8192 octets maximum) : paquet refuse, rien modifie.'
}
# L'icone versionnee en base64 doit decoder en vrai ICO des
# l'assemblage : un paquet aux empreintes concordantes mais a
# l'icone corrompue ne doit jamais etre produit.
$iconPayload = (Get-Content -LiteralPath (Join-Path $ScriptDir 'panda.ico.b64.txt') |
    ForEach-Object { $_.Trim() } |
    Where-Object { $_ -ne '' -and -not $_.StartsWith('#') }) -join ''
try { $iconBytes = [Convert]::FromBase64String($iconPayload) }
catch { throw "panda.ico.b64.txt ne decode pas en base64 valide : paquet refuse, rien modifie." }
$iconCount = if ($iconBytes.Length -ge 6) {
    [System.BitConverter]::ToUInt16($iconBytes, 4) } else { 0 }
if ($iconBytes.Length -le 6 -or $iconBytes[0] -ne 0 -or $iconBytes[1] -ne 0 -or
    $iconBytes[2] -ne 1 -or $iconBytes[3] -ne 0 -or $iconCount -lt 1 -or $iconCount -gt 32 -or
    $iconBytes.Length -lt (6 + 16 * $iconCount)) {
    throw "panda.ico.b64.txt ne decode pas en ICO valide : paquet refuse, rien modifie."
}
for ($i = 0; $i -lt $iconCount; $i++) {
    $entry = 6 + 16 * $i
    $size = [System.BitConverter]::ToUInt32($iconBytes, $entry + 8)
    $offset = [System.BitConverter]::ToUInt32($iconBytes, $entry + 12)
    if ($size -lt 1 -or $offset -lt (6 + 16 * $iconCount) -or
        ([int64]$offset + $size) -gt $iconBytes.Length) {
        throw "panda.ico.b64.txt ICO tronque (entree $i hors fichier) : paquet refuse, rien modifie."
    }
}


# Verification complete d'un Setup produit, en flux : prefixe
# egal a la souche, entrees exactes (noms, ordre, longueurs,
# empreintes contre les fichiers du paquet et SHA256SUMS.txt),
# pied magie/longueur/empreinte de la charge utile, fin de
# fichier exacte. Un Setup qui ne passe pas n'est jamais mis
# en place sous son nom final.
function Assert-SetupFile([string]$Path, [string]$StubPath,
        [string]$PackageDir, [string[]]$PayloadNames) {
    $sums = @{}
    foreach ($line in (Get-Content -LiteralPath (Join-Path $PackageDir 'SHA256SUMS.txt'))) {
        $line = $line.Trim()
        if ($line -eq '') { continue }
        if ($line -notmatch '^([0-9a-f]{64})  ([A-Za-z0-9._-]+)$') {
            throw "SHA256SUMS.txt illisible pendant la verification du Setup : $line"
        }
        $sums[$Matches[2]] = $Matches[1]
    }
    $stubLength = (Get-Item -LiteralPath $StubPath).Length
    $stubHash = (Get-FileHash -LiteralPath $StubPath -Algorithm SHA256).Hash.ToLowerInvariant()
    $stream = [System.IO.File]::OpenRead($Path)
    $prefixSha = [System.Security.Cryptography.SHA256]::Create()
    $payloadSha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $buffer = New-Object byte[] 1048576
        $remaining = [int64]$stubLength
        while ($remaining -gt 0) {
            $want = [int][Math]::Min([int64]$buffer.Length, $remaining)
            $read = $stream.Read($buffer, 0, $want)
            if ($read -le 0) { throw 'Setup tronque dans la souche.' }
            $prefixSha.TransformBlock($buffer, 0, $read, $null, 0) | Out-Null
            $remaining -= $read
        }
        $prefixSha.TransformFinalBlock((New-Object byte[] 0), 0, 0) | Out-Null
        $prefixHash = ([System.BitConverter]::ToString($prefixSha.Hash)).Replace('-', '').ToLowerInvariant()
        if ($prefixHash -ne $stubHash) {
            throw 'Setup incoherent : prefixe different de la souche.'
        }
        $payloadLength = [int64]0
        foreach ($name in $PayloadNames) {
            $nameLenBytes = Read-ExactBytes $stream 2
            $payloadSha.TransformBlock($nameLenBytes, 0, 2, $null, 0) | Out-Null
            $payloadLength += 2
            $nameLen = [System.BitConverter]::ToUInt16($nameLenBytes, 0)
            if ($nameLen -lt 1 -or $nameLen -gt 64) {
                throw "Setup incoherent : nom d'entree de $nameLen octets."
            }
            $nameBytes = Read-ExactBytes $stream $nameLen
            $payloadSha.TransformBlock($nameBytes, 0, $nameLen, $null, 0) | Out-Null
            $payloadLength += $nameLen
            $entryName = [System.Text.Encoding]::UTF8.GetString($nameBytes)
            if ($entryName -cne $name) {
                throw "Setup incoherent : entree '$entryName' au lieu de '$name'."
            }
            $lenBytes = Read-ExactBytes $stream 8
            $payloadSha.TransformBlock($lenBytes, 0, 8, $null, 0) | Out-Null
            $payloadLength += 8
            $dataLen = [System.BitConverter]::ToInt64($lenBytes, 0)
            $fileLength = (Get-Item -LiteralPath (Join-Path $PackageDir $name)).Length
            if ($dataLen -ne $fileLength -or $dataLen -le 0 -or
                $dataLen -gt 536870912) {
                throw "Setup incoherent : longueur de $name ($dataLen) differente du paquet ($fileLength)."
            }
            $entrySha = [System.Security.Cryptography.SHA256]::Create()
            try {
                $left = [int64]$dataLen
                while ($left -gt 0) {
                    $want = [int][Math]::Min([int64]$buffer.Length, $left)
                    $read = $stream.Read($buffer, 0, $want)
                    if ($read -le 0) { throw "Setup tronque dans $name." }
                    $payloadSha.TransformBlock($buffer, 0, $read, $null, 0) | Out-Null
                    $entrySha.TransformBlock($buffer, 0, $read, $null, 0) | Out-Null
                    $left -= $read
                    $payloadLength += $read
                }
                $entrySha.TransformFinalBlock((New-Object byte[] 0), 0, 0) | Out-Null
                $entryHash = ([System.BitConverter]::ToString($entrySha.Hash)).Replace('-', '').ToLowerInvariant()
            } finally { $entrySha.Dispose() }
            $fileHash = (Get-FileHash -LiteralPath (Join-Path $PackageDir $name) -Algorithm SHA256).Hash.ToLowerInvariant()
            if ($entryHash -ne $fileHash) {
                throw "Setup incoherent : empreinte de $name differente du paquet."
            }
            if ($name -ne 'SHA256SUMS.txt' -and
                (-not $sums.ContainsKey($name) -or $sums[$name] -ne $entryHash)) {
                throw "Setup incoherent : $name absent ou different dans SHA256SUMS.txt."
            }
        }
        if ($payloadLength -gt 1073741824) {
            throw 'Setup incoherent : charge utile trop grosse.'
        }
        $payloadSha.TransformFinalBlock((New-Object byte[] 0), 0, 0) | Out-Null
        $footer = Read-ExactBytes $stream 56
        $magic = [System.Text.Encoding]::ASCII.GetBytes("PANDIA-SETUP-V1`0")
        for ($i = 0; $i -lt 16; $i++) {
            if ($footer[$i] -ne $magic[$i]) {
                throw 'Setup incoherent : magie du pied illisible.'
            }
        }
        $declared = [System.BitConverter]::ToInt64($footer, 16)
        if ($declared -ne $payloadLength) {
            throw "Setup incoherent : longueur declaree $declared, reelle $payloadLength."
        }
        for ($i = 0; $i -lt 32; $i++) {
            if ($footer[24 + $i] -ne $payloadSha.Hash[$i]) {
                throw 'Setup incoherent : empreinte de la charge utile differente.'
            }
        }
        if ($stream.Position -ne $stream.Length) {
            throw 'Setup incoherent : octets en trop apres le pied.'
        }
    } finally {
        $stream.Dispose()
        $prefixSha.Dispose()
        $payloadSha.Dispose()
    }
}

if ($WhatIfPreference) { $Apply = $false }
$DryRun = -not $Apply
function Write-Step([string]$Message) {
    if ($DryRun) { Write-Host "[DRY-RUN] $Message" }
    else { Write-Host "[APPLY]   $Message" }
}

Write-Step "Paquet PandiaNeuf $Version -> $OutFull"
foreach ($f in $Files) { Write-Step "copier $($f.Dest)" }
if ($Portable) { Write-Step 'ecrire portable.txt (marqueur mode portable)' }
Write-Step 'ecrire VERSION.txt et SHA256SUMS.txt'
if ($Zip) { Write-Step "creer $ZipPath" }
if ($Setup) { Write-Step "creer $SetupPath (fichier unique, charge utile verifiee annexee)" }
if ($DryRun) {
    Write-Host 'Dry-run : rien n''a ete modifie. Relancer avec -Apply.'
    return
}
if (-not $Yes) {
    $answer = Read-Host "Assembler le paquet dans $OutFull ? (o/N)"
    if ($answer -notin @('o', 'O', 'oui', 'Oui')) {
        Write-Host 'Annule, rien n''a ete modifie.'
        return
    }
}

# Assemblage sans artefact partiel : tout ce que ce lancement
# cree est suivi ; en cas d'echec, seuls ces artefacts-la sont
# retires (jamais un fichier preexistant, le dossier de sortie
# etait nouveau ou vide, ZIP et Setup refuses s'ils existent).
# ZIP et Setup sont d'abord produits sous un nom temporaire
# unique, verifies, puis mis en place d'un seul deplacement.
$outDirExisted = Test-Path -LiteralPath $OutFull -PathType Container
$createdFiles = @()
$zipTemp = ''
$setupTemp = ''
$zipPlaced = $false
$setupPlaced = $false
function Remove-CreatedArtifacts {
    foreach ($temp in @($zipTemp, $setupTemp)) {
        if ($temp -and (Test-Path -LiteralPath $temp -PathType Leaf)) {
            try { [System.IO.File]::Delete($temp) }
            catch { Write-Warning "Temporaire conserve : $temp" }
        }
    }
    if ($zipPlaced -and (Test-Path -LiteralPath $ZipPath -PathType Leaf)) {
        try { [System.IO.File]::Delete($ZipPath) }
        catch { Write-Warning "ZIP partiel conserve : $ZipPath" }
    }
    if ($setupPlaced -and (Test-Path -LiteralPath $SetupPath -PathType Leaf)) {
        try { [System.IO.File]::Delete($SetupPath) }
        catch { Write-Warning "Setup partiel conserve : $SetupPath" }
    }
    foreach ($name in $createdFiles) {
        $path = Join-Path $OutFull $name
        if (Test-Path -LiteralPath $path -PathType Leaf) {
            try { [System.IO.File]::Delete($path) }
            catch { Write-Warning "Fichier partiel conserve : $path" }
        }
    }
    if (-not $outDirExisted -and
        (Test-Path -LiteralPath $OutFull -PathType Container) -and
        @(Get-ChildItem -LiteralPath $OutFull -Force).Count -eq 0) {
        try { [System.IO.Directory]::Delete($OutFull, $false) }
        catch { Write-Warning "Dossier partiel conserve : $OutFull" }
    }
}
try {
    New-Item -ItemType Directory -Force -Path $OutFull | Out-Null
    foreach ($f in $Files) {
        $dest = Join-Path $OutFull $f.Dest
        Copy-Item -LiteralPath $f.Source -Destination $dest
        $createdFiles += $f.Dest
        # Copie verifiee : l'empreinte du fichier assemble est
        # celle de la source, sinon paquet refuse et retire.
        $sourceHash = (Get-FileHash -LiteralPath $f.Source -Algorithm SHA256).Hash
        $destHash = (Get-FileHash -LiteralPath $dest -Algorithm SHA256).Hash
        if ($sourceHash -ne $destHash) {
            throw "Copie corrompue pendant l'assemblage : $($f.Dest)"
        }
    }
    if ($Portable) {
        # Marqueur exact attendu par l'app (settings.rs :
        # PORTABLE_MARKER_TEXT, premiere ligne) ; jamais copie
        # par install.ps1/update.ps1 dans une installation.
        Set-Content -LiteralPath (Join-Path $OutFull 'portable.txt') `
            -Value 'Pandia portable' -Encoding ASCII
        $createdFiles += 'portable.txt'
    }
    Set-Content -LiteralPath (Join-Path $OutFull 'VERSION.txt') `
        -Value "PandiaNeuf $Version" -Encoding ASCII
    $createdFiles += 'VERSION.txt'
    $sumNames = @($Files | ForEach-Object { $_.Dest }) + 'VERSION.txt'
    if ($Portable) { $sumNames += 'portable.txt' }
    $lines = foreach ($name in $sumNames) {
        $hash = (Get-FileHash -LiteralPath (Join-Path $OutFull $name) -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $name"
    }
    Set-Content -LiteralPath (Join-Path $OutFull 'SHA256SUMS.txt') `
        -Value $lines -Encoding ASCII
    $createdFiles += 'SHA256SUMS.txt'
    if ($Zip) {
        $zipTemp = "$ZipPath.tmp-$([System.Guid]::NewGuid().ToString('N')).zip"
        Compress-Archive -LiteralPath $OutFull -DestinationPath $zipTemp
        if (-not (Test-Path -LiteralPath $zipTemp -PathType Leaf) -or
            (Get-Item -LiteralPath $zipTemp).Length -le 0) {
            throw 'ZIP produit vide ou absent : paquet refuse.'
        }
        [System.IO.File]::Move($zipTemp, $ZipPath)
        $zipPlaced = $true
        $zipTemp = ''
        Write-Host "ZIP cree : $ZipPath"
    }
    if ($Setup) {
        # Charge utile = fichiers du paquet assemble, ordre fixe de
        # la liste blanche setup/src/lib.rs (PAYLOAD_FILES), entrees
        # [nom_len u16][nom][data_len u64][data], pied magie +
        # longueur + SHA-256 de la charge utile. Ecriture en flux :
        # libmpv fait ~123 Mo, aucun chargement complet en memoire.
        $payloadNames = @('PandiaNeuf.exe', 'libmpv-2.dll', 'install.ps1',
            'uninstall.ps1', 'update.ps1', 'LICENCES.txt', 'NOTICES-TIERS.txt',
            'NOTES-VERSION.txt', 'panda.ico.b64.txt', 'README.md',
            'VERSION.txt', 'SHA256SUMS.txt')
        $payloadTotal = [int64]0
        foreach ($name in $payloadNames) {
            $item = Get-Item -LiteralPath (Join-Path $OutFull $name) -ErrorAction SilentlyContinue
            if (-not $item) {
                throw "Fichier du paquet absent pour le Setup : $name"
            }
            if ($item.Length -le 0 -or $item.Length -gt 536870912) {
                throw "Fichier du paquet hors bornes pour le Setup : $name"
            }
            $payloadTotal += $item.Length + 2 + $name.Length + 8
        }
        if ($payloadTotal -gt 1073741824) {
            throw 'Charge utile trop grosse pour le Setup : paquet refuse.'
        }
        $setupTemp = "$SetupPath.tmp-$([System.Guid]::NewGuid().ToString('N'))"
        $sha = [System.Security.Cryptography.SHA256]::Create()
        $payloadLength = [int64]0
        $out = [System.IO.File]::Open($setupTemp, [System.IO.FileMode]::CreateNew)
        try {
            $stub = [System.IO.File]::OpenRead($SetupExePath)
            try { $stub.CopyTo($out) } finally { $stub.Dispose() }
            $buffer = New-Object byte[] 1048576
            foreach ($name in $payloadNames) {
                $nameBytes = [System.Text.Encoding]::UTF8.GetBytes($name)
                $fileInfo = Get-Item -LiteralPath (Join-Path $OutFull $name)
                $header = New-Object System.IO.MemoryStream
                $header.Write([System.BitConverter]::GetBytes([uint16]$nameBytes.Length), 0, 2)
                $header.Write($nameBytes, 0, $nameBytes.Length)
                $header.Write([System.BitConverter]::GetBytes([int64]$fileInfo.Length), 0, 8)
                $headerBytes = $header.ToArray()
                $header.Dispose()
                $out.Write($headerBytes, 0, $headerBytes.Length)
                $sha.TransformBlock($headerBytes, 0, $headerBytes.Length, $null, 0) | Out-Null
                $payloadLength += $headerBytes.Length
                $fileStream = [System.IO.File]::OpenRead((Join-Path $OutFull $name))
                try {
                    $copied = [int64]0
                    while (($read = $fileStream.Read($buffer, 0, $buffer.Length)) -gt 0) {
                        $out.Write($buffer, 0, $read)
                        $sha.TransformBlock($buffer, 0, $read, $null, 0) | Out-Null
                        $payloadLength += $read
                        $copied += $read
                    }
                    if ($copied -ne $fileInfo.Length) {
                        throw "Fichier change pendant l'assemblage du Setup : $name"
                    }
                } finally { $fileStream.Dispose() }
            }
            $sha.TransformFinalBlock((New-Object byte[] 0), 0, 0) | Out-Null
            $footer = New-Object System.IO.MemoryStream
            $footer.Write([System.Text.Encoding]::ASCII.GetBytes("PANDIA-SETUP-V1`0"), 0, 16)
            $footer.Write([System.BitConverter]::GetBytes([int64]$payloadLength), 0, 8)
            $footer.Write($sha.Hash, 0, 32)
            $footerBytes = $footer.ToArray()
            $footer.Dispose()
            $out.Write($footerBytes, 0, $footerBytes.Length)
            $out.Flush()
        } finally {
            $out.Dispose()
            $sha.Dispose()
        }
        # Relecture complete avant mise en place : souche,
        # entrees, empreintes, pied, fin exacte.
        Assert-SetupFile $setupTemp $SetupExePath $OutFull $payloadNames
        [System.IO.File]::Move($setupTemp, $SetupPath)
        $setupPlaced = $true
        $setupTemp = ''
        $setupHash = (Get-FileHash -LiteralPath $SetupPath -Algorithm SHA256).Hash.ToLowerInvariant()
        Write-Host "Setup cree et verifie en entier : $SetupPath"
        Write-Host "SHA256 du Setup : $setupHash"
    }
} catch {
    $failure = $_
    Remove-CreatedArtifacts
    throw $failure
}
Write-Host "Paquet pret : $OutFull"
if ($Portable) {
    Write-Host 'Portable : extraire puis lancer PandiaNeuf.exe ; donnees dans PandiaNeufData a cote, rien dans le profil Windows.'
} else {
    Write-Host 'Installer ensuite : .\install.ps1 -Apply -RegisterAssociations -SourceDir <dossier du paquet> -Version <version du paquet> ; mettre a jour : .\update.ps1 -Apply -SourceDir <dossier du paquet>'
    if ($Setup) {
        Write-Host 'Ou distribuer le fichier unique Pandia-Setup : double-clic, choix explicites, aucun droit administrateur.'
    }
}
