<#
.SYNOPSIS
    Installe Pandia comme un vrai logiciel, pour l'utilisateur courant.

.DESCRIPTION
    Copie l'exécutable release et libmpv-2.dll dans
    %LOCALAPPDATA%\Programs\Pandia, écrit repo-path.txt (à côté de
    l'exe et dans %APPDATA%\Pandia) pour que le bouton Mettre à jour
    retrouve le dépôt, puis crée le raccourci Bureau « Pandia ».
    Aucun droit administrateur, rien hors du profil utilisateur.
    Le bouton Mettre à jour remplacera ensuite cet exe installé
    et le relancera, DLL et repo-path.txt conservés.

    Prérequis : Pandia compilé en release et libmpv-2.dll présente
    dans le dossier rust du dépôt.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\Install-Pandia.ps1
#>
[CmdletBinding()]
param(
    [string]$RepoPath,
    [string]$SourceExe,
    [string]$DllPath,
    [string]$InstallDir = (Join-Path $env:LOCALAPPDATA 'Programs\Pandia')
)

$ErrorActionPreference = 'Stop'

if (-not $RepoPath) {
    # Ce script vit dans rust\installer : la racine du dépôt est
    # deux niveaux au-dessus.
    $RepoPath = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
}
$RepoPath = (Resolve-Path -LiteralPath $RepoPath).Path
if (-not $SourceExe) {
    $SourceExe = Join-Path $RepoPath 'rust\target\release\pandia-prototype.exe'
}
if (-not $DllPath) {
    $DllPath = Join-Path $RepoPath 'rust\libmpv-2.dll'
}

if (-not (Test-Path -LiteralPath (Join-Path $RepoPath '.git')) -or
    -not (Test-Path -LiteralPath (Join-Path $RepoPath 'rust\Cargo.toml'))) {
    throw "Dépôt Pandia introuvable : $RepoPath"
}
if (-not (Test-Path -LiteralPath $SourceExe -PathType Leaf)) {
    throw "Exécutable release introuvable : $SourceExe (compiler d'abord en release)."
}
if (-not (Test-Path -LiteralPath $DllPath -PathType Leaf)) {
    throw "libmpv-2.dll introuvable : $DllPath"
}

$targetExe = Join-Path $InstallDir 'Pandia.exe'
$running = Get-Process -Name 'Pandia' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -eq $targetExe }
if ($running) {
    throw 'Pandia installé est en cours d''exécution : ferme-le puis relance ce script.'
}

New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
Copy-Item -LiteralPath $SourceExe -Destination $targetExe -Force
Copy-Item -LiteralPath $DllPath -Destination (Join-Path $InstallDir 'libmpv-2.dll') -Force

# Dossier d'installation propre : Pandia.exe, libmpv-2.dll et
# repo-path.txt seulement. On retire les restes connus d'une
# mise à jour interrompue, jamais un fichier inconnu.
foreach ($leftover in 'Pandia.previous.exe', 'Pandia.exe.new', 'Pandia.exe.dead', 'pandia-prototype.exe') {
    $leftoverPath = Join-Path $InstallDir $leftover
    if (Test-Path -LiteralPath $leftoverPath -PathType Leaf) {
        Remove-Item -LiteralPath $leftoverPath -Force
    }
}

# Pointeur dépôt : à côté de l'exe, plus repli AppData.
Set-Content -LiteralPath (Join-Path $InstallDir 'repo-path.txt') -Value $RepoPath -Encoding UTF8
$appdataPandia = Join-Path $env:APPDATA 'Pandia'
New-Item -ItemType Directory -Force -Path $appdataPandia | Out-Null
Set-Content -LiteralPath (Join-Path $appdataPandia 'repo-path.txt') -Value $RepoPath -Encoding UTF8

$desktop = [Environment]::GetFolderPath('Desktop')
$shortcutPath = Join-Path $desktop 'Pandia.lnk'
$shell = New-Object -ComObject WScript.Shell
$shortcut = $shell.CreateShortcut($shortcutPath)
$shortcut.TargetPath = $targetExe
$shortcut.WorkingDirectory = $InstallDir
# Icône panda embarquée dans l'exe (ressource Windows, voir build.rs).
$shortcut.IconLocation = "$targetExe,0"
$shortcut.Description = 'Pandia, lecteur multimédia'
$shortcut.Save()

Write-Host "Pandia installé : $targetExe"
Write-Host "Raccourci Bureau : $shortcutPath"
Write-Host "Dépôt pour les mises à jour : $RepoPath"
