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

if ($Version -notmatch '^[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.-]+)?$') {
    throw "Version invalide (semver attendu) : $Version"
}
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $OutDir) {
    $suffix = if ($Portable) { '-portable' } else { '' }
    $OutDir = Join-Path $ScriptDir "PandiaNeuf-$Version$suffix"
}
$OutFull = [System.IO.Path]::GetFullPath($OutDir)
$ZipPath = "$OutFull.zip"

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
# Executable et DLL doivent etre de vrais binaires Windows PE
# (MZ + signature PE\0\0 a l'offset e_lfanew), jamais un fichier
# texte renomme embarque par erreur.
foreach ($bin in @($ExePath, $DllPath)) {
    $bytes = [System.IO.File]::ReadAllBytes($bin)
    if ($bytes.Length -lt 0x40 -or $bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) {
        throw "Binaire Windows invalide (en-tete MZ absent) : $bin"
    }
    $pe = [System.BitConverter]::ToInt32($bytes, 0x3C)
    if ($pe -lt 0 -or $pe + 4 -gt $bytes.Length -or
        $bytes[$pe] -ne 0x50 -or $bytes[$pe + 1] -ne 0x45 -or
        $bytes[$pe + 2] -ne 0 -or $bytes[$pe + 3] -ne 0) {
        throw "Binaire Windows invalide (signature PE absente) : $bin"
    }
}
if ((Test-Path -LiteralPath $OutFull) -and
    @(Get-ChildItem -LiteralPath $OutFull -Force).Count -gt 0) {
    throw "Dossier de sortie non vide, refus d'ecraser : $OutFull"
}
if ($Zip -and (Test-Path -LiteralPath $ZipPath)) {
    throw "ZIP deja present, refus d'ecraser : $ZipPath"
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

Assert-ExeVersionMatches $ExePath $Version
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
    $iconBytes[2] -ne 1 -or $iconBytes[3] -ne 0 -or $iconCount -lt 1 -or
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

New-Item -ItemType Directory -Force -Path $OutFull | Out-Null
foreach ($f in $Files) {
    Copy-Item -LiteralPath $f.Source -Destination (Join-Path $OutFull $f.Dest)
}
if ($Portable) {
    # Marqueur exact attendu par l'app (settings.rs :
    # PORTABLE_MARKER_TEXT, premiere ligne) ; jamais copie
    # par install.ps1/update.ps1 dans une installation.
    Set-Content -LiteralPath (Join-Path $OutFull 'portable.txt') `
        -Value 'Pandia portable' -Encoding ASCII
}
Set-Content -LiteralPath (Join-Path $OutFull 'VERSION.txt') `
    -Value "PandiaNeuf $Version" -Encoding ASCII
$sumNames = @($Files | ForEach-Object { $_.Dest }) + 'VERSION.txt'
if ($Portable) { $sumNames += 'portable.txt' }
$lines = foreach ($name in $sumNames) {
    $hash = (Get-FileHash -LiteralPath (Join-Path $OutFull $name) -Algorithm SHA256).Hash.ToLowerInvariant()
    "$hash  $name"
}
Set-Content -LiteralPath (Join-Path $OutFull 'SHA256SUMS.txt') `
    -Value $lines -Encoding ASCII
if ($Zip) {
    Compress-Archive -LiteralPath $OutFull -DestinationPath $ZipPath
    Write-Host "ZIP cree : $ZipPath"
}
Write-Host "Paquet pret : $OutFull"
if ($Portable) {
    Write-Host 'Portable : extraire puis lancer PandiaNeuf.exe ; donnees dans PandiaNeufData a cote, rien dans le profil Windows.'
} else {
    Write-Host 'Installer ensuite : .\install.ps1 -Apply -RegisterAssociations -SourceDir <dossier du paquet> -Version <version du paquet> ; mettre a jour : .\update.ps1 -Apply -SourceDir <dossier du paquet>'
}
