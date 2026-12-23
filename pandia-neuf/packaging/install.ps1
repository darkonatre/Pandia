<#
.SYNOPSIS
    Installe PandiaNeuf pour l'utilisateur courant, sans droits
    administrateur, par defaut dans %LOCALAPPDATA%\Programs\PandiaNeuf,
    ou dans le dossier local choisi avec -InstallDir (feuille PandiaNeuf).

.DESCRIPTION
    Script prudent, en ASCII volontairement (encodage PowerShell 5.1) :
    - SANS -Apply : dry-run, il affiche le plan et ne touche a rien.
    - AVEC -Apply : demande confirmation (sauf -Yes), puis copie
      uniquement une liste blanche de fichiers dans le dossier
      PandiaNeuf, cree les raccourcis Bureau + Menu demarrer
      portant l'AppUserModelID stable Pandia.PandiaNeuf
      (System.AppUserModel.ID, meme identite que le processus :
      Jump List et recents Windows rattaches a Pandia installe).
      Preflight COM avant toute copie quand des raccourcis sont
      demandes : raccourci temporaire unique cree, identifiant
      pose et relu, temporaire nettoye ; echec = refus avant
      modification, jamais une installation partielle muette.
      Premiere installation avec cette identite : si Pandia
      etait epingle a la barre des taches avant, desepingler
      puis reepingler apres installation pour que Windows
      rattache l'epinglage a la nouvelle identite.
    - Cle Applications par defaut (Jump List visible sans
      forcer les associations) : HKCU\Software\Classes\
      Applications\PandiaNeuf.exe (FriendlyAppName, DefaultIcon,
      shell\open\command) SANS SupportedTypes ni NoOpenWith
      quand les associations ne sont pas demandees, pour
      l'enregistrement automatique Microsoft du type lu.
      Propriete stricte : cle etrangere/partielle = refus
      avant modification, snapshot/restauration en echec.
      Un SupportedTypes vide ou complet deja enregistre
      est conserve tel quel sans -RegisterAssociations
      (aucun type ajoute ni retire, dit dans le plan).
    - Associations de fichiers : uniquement avec
      -RegisterAssociations, uniquement sous HKCU, pour apparaitre
      dans "Ouvrir avec" et les reglages Windows (SupportedTypes
      et capacites en plus). Propriete stricte aussi pour les
      ProgID, les capacites et RegisteredApplications : cle
      etrangere = refus avant les copies, snapshot recursif
      avant ecriture et restauration en cas d'echec. JAMAIS de
      UserChoice, JAMAIS HKLM,
      JAMAIS de choix par defaut force : le defaut appartient a
      l'utilisateur dans les reglages.
    - Raccourci PandiaNeuf.lnk deja present : ecrase seulement
      si sa cible est exactement l'executable installe ou la
      source de ce paquet ; cible etrangere/illisible = refus
      avant modification. Sonde d'ecriture bornee (temporaire
      unique cree et supprime) dans chaque dossier destination
      demande, avant copies : OneDrive/ACL/CFA bloquant =
      refus avant modification.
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
    [switch]$NoStartMenuShortcut,
    # Dossier parent ou dossier exact PandiaNeuf choisi.
    [string]$InstallDir = ''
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
$NoticesName = 'NOTICES-TIERS.txt'
# Identite Shell stable (jump_list.rs cote application) :
# le meme AppUserModelID sur le processus et sur les
# raccourcis installes rattache fenetre, epinglage, Jump
# List et recents Windows a Pandia installe. Ne jamais
# changer sans migration (Windows en ferait une autre
# application). Mise a jour/rollback reposent
# l'identifiant sur les raccourcis existants a cible
# verifiee sans les recreer, desinstallation les
# retire comme avant.
$AppUserModelId = 'Pandia.PandiaNeuf'
$ApplicationsKey = "HKCU:\Software\Classes\Applications\$ExeName"

function Initialize-ShortcutAppIdHelper {
    # WScript.Shell ne sait pas ecrire la propriete shell
    # System.AppUserModel.ID d'un raccourci : petit aide
    # COM borne (IShellLink/IPersistFile/IPropertyStore,
    # code fixe ci-dessous, aucun parametre interpole
    # dans le code, chemins passes en arguments). Compile
    # une seule fois par session, avant toute copie en
    # mode -Apply : un echec refuse l'installation avant
    # modification plutot que livrer des raccourcis sans
    # identite en silence.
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
                // STGM_READWRITE = 2.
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
            // Relecture de controle : l'identifiant relu du
            // raccourci enregistre doit etre exactement
            // celui demande, sinon echec franc.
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
                // STGM_READ = 0.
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

function Set-ShortcutAppUserModelId([string]$ShortcutPath) {
    # Raccourci vise deja borne par l'appelant (nom exact
    # PandiaNeuf.lnk, Bureau/Menu demarrer de l'utilisateur).
    [PandiaNeufShell.ShortcutAppId]::Set($ShortcutPath, $AppUserModelId)
}

function Assert-ShortcutDestination([string]$ShortcutPath) {
    # Destination raccourci bornee : nom exact, et jamais
    # un lien (reparse/symlink) ni un dossier preexistant
    # suivi/ecrase en silence, comme les autres
    # destinations de l'installation.
    if ((Split-Path -Leaf $ShortcutPath) -ine 'PandiaNeuf.lnk') {
        throw "Refus : raccourci inattendu '$ShortcutPath'. Rien modifie."
    }
    if (Test-Path -LiteralPath $ShortcutPath) {
        $item = Get-Item -LiteralPath $ShortcutPath -Force
        if ($item.Attributes -band
                [System.IO.FileAttributes]::ReparsePoint) {
            throw "Refus : $ShortcutPath est un lien (reparse point). Rien modifie."
        }
        if (-not (Test-Path -LiteralPath $ShortcutPath -PathType Leaf)) {
            throw "Refus : $ShortcutPath existe et n'est pas un fichier. Rien modifie."
        }
    }
}

function Assert-ExistingShortcutOwnership([string]$ShortcutPath,
        [string]$InstallDir, [string]$SourceExe) {
    # Propriete stricte, avant toute modification : un
    # PandiaNeuf.lnk deja present (Bureau/Menu demandes)
    # n'est ecrase que si sa cible lue est exactement
    # l'executable installe ou exactement l'executable
    # source de ce paquet (ancienne copie reconnue :
    # raccourci cree a la main vers la copie a
    # installer). Cible etrangere, vide ou illisible =
    # refus franc, jamais d'ecrasement : renommer le
    # raccourci ou relancer avec -NoDesktopShortcut /
    # -NoStartMenuShortcut. Lecture seule (aucun Save).
    Assert-ShortcutDestination $ShortcutPath
    if (-not (Test-Path -LiteralPath $ShortcutPath -PathType Leaf)) {
        return
    }
    try {
        $shell = New-Object -ComObject WScript.Shell
        $target = $shell.CreateShortcut($ShortcutPath).TargetPath
    } catch {
        throw "Refus : raccourci existant illisible $ShortcutPath ($($_.Exception.Message)). Rien modifie."
    }
    if ([string]::IsNullOrWhiteSpace($target)) {
        throw "Refus : raccourci existant sans cible lisible $ShortcutPath. Rien modifie."
    }
    $targetExpanded =
        [System.Environment]::ExpandEnvironmentVariables($target)
    if (-not [System.IO.Path]::IsPathRooted($targetExpanded)) {
        throw "Refus : cible relative illisible du raccourci existant $ShortcutPath. Rien modifie."
    }
    try {
        $targetFull = [System.IO.Path]::GetFullPath($targetExpanded)
    } catch {
        throw "Refus : cible illisible du raccourci existant $ShortcutPath. Rien modifie."
    }
    $installedExe = [System.IO.Path]::GetFullPath(
        (Join-Path $InstallDir $ExeName))
    $sourceFull = [System.IO.Path]::GetFullPath($SourceExe)
    if ($targetFull -ine $installedExe -and
            $targetFull -ine $sourceFull) {
        throw "Refus : le raccourci existant $ShortcutPath vise '$targetFull', ni l'executable installe ni la source de ce paquet : jamais ecrase. Renommez-le ou relancez sans ce raccourci. Rien modifie."
    }
}

function Test-DestinationWritable([string]$Dir, [string]$Label,
        [bool]$AllowMissingDir) {
    # Sonde bornee avant copies : un temporaire unique
    # cree puis supprime exactement dans chaque dossier
    # destination demande (ou son ancetre existant le
    # plus proche si le dossier d'installation n'existe
    # pas encore), pour refuser avant modification si
    # OneDrive, une ACL ou l'acces controle aux dossiers
    # (CFA) bloquerait l'ecriture reelle. Echec de
    # creation ou de nettoyage = refus avant copies.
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

function Test-ShortcutAppIdPreflight([string]$TargetExe) {
    # Preflight COM borne, AVANT toute copie/modification :
    # un raccourci temporaire unique dans un dossier
    # temporaire unique, identifiant pose puis relu
    # (Set-ShortcutAppUserModelId relit et compare), puis
    # nettoyage du seul temporaire cree par ce preflight.
    # Tout echec refuse l'installation avant modification :
    # jamais de binaires copies puis des raccourcis sans
    # identite (installation partielle muette).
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
        Set-ShortcutAppUserModelId $shortcut
    } catch {
        throw "Preflight raccourcis (COM/AppUserModelID) echoue avant toute modification, installation refusee : $($_.Exception.Message)"
    } finally {
        # Nettoyage borne : uniquement le raccourci et le
        # dossier crees ci-dessus, verifies par nom exact
        # et parent temporaire exact.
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
    Write-Host "Preflight raccourcis OK : AppUserModelID $AppUserModelId pose et relu sur raccourci temporaire (nettoye)."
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

function Register-InstalledAppEntry([string]$InstalledVersion,
        [string]$IconLocation) {
    $known = @($ExeName, $LibMpvName, $IconName, $PandaPngName,
        'uninstall.ps1', 'update.ps1', $LicencesName, $NoticesName,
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
$AssociationExts = @($VideoExts + $AudioExts + $PlaylistExts)
$AssociationFamilies = @(
    @{ ProgId = 'PandiaNeuf.Video';    Desc = 'Video Pandia';            Exts = $VideoExts }
    @{ ProgId = 'PandiaNeuf.Audio';    Desc = 'Audio Pandia';            Exts = $AudioExts }
    @{ ProgId = 'PandiaNeuf.Playlist'; Desc = 'Liste de lecture Pandia'; Exts = $PlaylistExts }
)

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
            throw "Refus : sous-cle inconnue '$name' dans $What (cle etrangere ou partielle, jamais ecrasee). Rien modifie."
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
            throw "Refus : valeur inconnue '$name' dans $What (cle etrangere ou partielle, jamais ecrasee). Rien modifie."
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
        throw "Refus : valeur $Name inattendue dans $What (cle etrangere, jamais ecrasee). Rien modifie."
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
                throw "Refus : type inconnu '$name' dans SupportedTypes (cle etrangere, jamais ecrasee). Rien modifie."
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


# --- Associations opt-in (ProgID, capacites) --------------
# Meme propriete stricte que la cle Applications, avant
# les copies : chaque ProgID, l'arbre capacites
# HKCU\Software\PandiaNeuf et notre valeur
# RegisteredApplications deja presents doivent etre
# exactement les notres (inventaire connu, valeurs
# exactes), les pieces manquantes d'une cle a nous sont
# completees, toute cle etrangere refuse avant
# modification. Snapshot recursif avant ecriture,
# restauration de chaque arbre (et de notre seule valeur
# RegisteredApplications, cle partagee) en cas d'echec.

function Assert-AssociationsOwnership([string]$Dir) {
    $expectedCommand = Get-ApplicationsExpectedCommand $Dir
    $expectedIcons = @(
        ('"' + (Join-Path $Dir 'panda.ico') + '",0'),
        ('"' + (Join-Path $Dir $ExeName) + '",0'))
    foreach ($family in $AssociationFamilies) {
        $key = "HKCU:\Software\Classes\$($family.ProgId)"
        if (-not (Test-Path $key)) { continue }
        $root = Get-Item $key
        Assert-ApplicationsSubKeys $root @('DefaultIcon', 'shell') $key
        Assert-ApplicationsValueNames $root @('') $key
        Assert-ApplicationsValue $root '' @($family.Desc) $key
        if (Test-Path "$key\DefaultIcon") {
            $icon = Get-Item "$key\DefaultIcon"
            Assert-ApplicationsSubKeys $icon @() "$key\DefaultIcon"
            Assert-ApplicationsValueNames $icon @('') `
                "$key\DefaultIcon"
            Assert-ApplicationsValue $icon '' $expectedIcons `
                "$key\DefaultIcon"
        }
        if (Test-Path "$key\shell") {
            $shell = Get-Item "$key\shell"
            Assert-ApplicationsSubKeys $shell @('open') "$key\shell"
            Assert-ApplicationsValueNames $shell @() "$key\shell"
        }
        if (Test-Path "$key\shell\open") {
            $open = Get-Item "$key\shell\open"
            Assert-ApplicationsSubKeys $open @('command') `
                "$key\shell\open"
            Assert-ApplicationsValueNames $open `
                @('FriendlyAppName') "$key\shell\open"
            Assert-ApplicationsValue $open 'FriendlyAppName' `
                @('Pandia') "$key\shell\open"
        }
        if (Test-Path "$key\shell\open\command") {
            $command = Get-Item "$key\shell\open\command"
            Assert-ApplicationsSubKeys $command @() `
                "$key\shell\open\command"
            Assert-ApplicationsValueNames $command @('') `
                "$key\shell\open\command"
            Assert-ApplicationsValue $command '' `
                @($expectedCommand) "$key\shell\open\command"
        }
    }
    $rootKey = "HKCU:\Software\$AppName"
    $capsKey = "$rootKey\Capabilities"
    if (Test-Path $rootKey) {
        $root = Get-Item $rootKey
        Assert-ApplicationsSubKeys $root @('Capabilities') $rootKey
        Assert-ApplicationsValueNames $root @() $rootKey
    }
    if (Test-Path $capsKey) {
        $caps = Get-Item $capsKey
        Assert-ApplicationsSubKeys $caps @('FileAssociations') `
            $capsKey
        Assert-ApplicationsValueNames $caps `
            @('ApplicationName', 'ApplicationDescription') $capsKey
        Assert-ApplicationsValue $caps 'ApplicationName' `
            @('Pandia') $capsKey
        Assert-ApplicationsValue $caps 'ApplicationDescription' `
            @('Lecteur multimedia Pandia') $capsKey
    }
    if (Test-Path "$capsKey\FileAssociations") {
        $assoc = Get-Item "$capsKey\FileAssociations"
        Assert-ApplicationsSubKeys $assoc @() `
            "$capsKey\FileAssociations"
        foreach ($name in @($assoc.GetValueNames())) {
            $family = $AssociationFamilies |
                Where-Object { $name -in $_.Exts } |
                Select-Object -First 1
            if ($null -eq $family) {
                throw "Refus : extension inconnue '$name' dans $capsKey\FileAssociations (capacites etrangeres). Rien modifie."
            }
            Assert-ApplicationsValue $assoc $name `
                @($family.ProgId) "$capsKey\FileAssociations"
        }
    }
    $regApps = 'HKCU:\Software\RegisteredApplications'
    if (Test-Path $regApps) {
        Assert-ApplicationsValue (Get-Item $regApps) $AppName `
            @("Software\$AppName\Capabilities") $regApps
    }
}

function Write-AssociationsRegistration([string]$Dir,
        [string]$IconPath) {
    Assert-AssociationsOwnership $Dir
    $exeDest = Join-Path $Dir $ExeName
    $command = '"' + $exeDest + '" "%1"'
    $iconValue = '"' + $IconPath + '",0'
    $capsKey = "HKCU:\Software\$AppName\Capabilities"
    $regApps = 'HKCU:\Software\RegisteredApplications'
    # Snapshot recursif de chaque arbre touche, plus notre
    # seule valeur RegisteredApplications (cle partagee :
    # les valeurs des autres applications ne sont ni lues
    # en snapshot ni restaurees).
    # Si RegisteredApplications n'existait pas, sa
    # restauration retire notre valeur et peut laisser la
    # cle partagee vide, sans valeur : inoffensif.
    $snapshots = @()
    foreach ($family in $AssociationFamilies) {
        $key = "HKCU:\Software\Classes\$($family.ProgId)"
        $snapshots += @{ Path = $key;
            Snapshot = Get-RegistryTreeSnapshot $key }
    }
    $snapshots += @{ Path = "HKCU:\Software\$AppName";
        Snapshot = Get-RegistryTreeSnapshot `
            "HKCU:\Software\$AppName" }
    $regValueExisted = $false
    if ((Test-Path $regApps) -and
            @((Get-Item $regApps).GetValueNames()) -contains
                $AppName) {
        # Propriete deja verifiee : String exacte attendue,
        # la restauration reecrit cette meme valeur.
        $regValueExisted = $true
    }
    try {
        # Reverifier au plus pres de l'ecriture.
        Assert-AssociationsOwnership $Dir
        foreach ($family in $AssociationFamilies) {
            $base = "HKCU:\Software\Classes\$($family.ProgId)"
            New-Item -Path $base -Force -ErrorAction Stop |
                Out-Null
            Set-Item -Path $base -Value $family.Desc `
                -ErrorAction Stop
            New-Item -Path "$base\DefaultIcon" -Force `
                -ErrorAction Stop | Out-Null
            Set-Item -Path "$base\DefaultIcon" -Value $iconValue `
                -ErrorAction Stop
            New-Item -Path "$base\shell\open\command" -Force `
                -ErrorAction Stop | Out-Null
            New-ItemProperty -Path "$base\shell\open" `
                -Name 'FriendlyAppName' -Value 'Pandia' `
                -PropertyType String -Force -ErrorAction Stop |
                Out-Null
            Set-Item -Path "$base\shell\open\command" `
                -Value $command -ErrorAction Stop
        }
        # ApplicationName d'abord : une interruption laisse
        # des capacites reconnaissables comme les notres.
        New-Item -Path $capsKey -Force -ErrorAction Stop |
            Out-Null
        New-ItemProperty -Path $capsKey -Name 'ApplicationName' `
            -Value 'Pandia' -PropertyType String -Force `
            -ErrorAction Stop | Out-Null
        New-ItemProperty -Path $capsKey `
            -Name 'ApplicationDescription' `
            -Value 'Lecteur multimedia Pandia' `
            -PropertyType String -Force -ErrorAction Stop |
            Out-Null
        New-Item -Path "$capsKey\FileAssociations" -Force `
            -ErrorAction Stop | Out-Null
        foreach ($family in $AssociationFamilies) {
            foreach ($ext in $family.Exts) {
                New-ItemProperty `
                    -Path "$capsKey\FileAssociations" -Name $ext `
                    -Value $family.ProgId -PropertyType String `
                    -Force -ErrorAction Stop | Out-Null
            }
        }
        New-Item -Path $regApps -Force -ErrorAction Stop |
            Out-Null
        New-ItemProperty -Path $regApps -Name $AppName `
            -Value "Software\$AppName\Capabilities" `
            -PropertyType String -Force -ErrorAction Stop |
            Out-Null
        # Relecture exacte : propriete + pieces presentes.
        Assert-AssociationsOwnership $Dir
        foreach ($family in $AssociationFamilies) {
            $base = "HKCU:\Software\Classes\$($family.ProgId)"
            if ([string](Get-Item $base).GetValue('') -ine
                    $family.Desc -or
                    [string](Get-Item `
                        "$base\shell\open\command").GetValue('') `
                        -ine $command) {
                throw "Relecture ProgID $($family.ProgId) differente de l'ecriture."
            }
        }
        $assoc = Get-Item "$capsKey\FileAssociations"
        if (@($assoc.GetValueNames()).Count -ne
                $AssociationExts.Count) {
            throw 'Relecture capacites incomplete.'
        }
        if ([string](Get-Item $regApps).GetValue($AppName) -ine
                "Software\$AppName\Capabilities") {
            throw 'Relecture RegisteredApplications differente.'
        }
    } catch {
        $failure = $_.Exception.Message
        $restoreErrors = @()
        foreach ($entry in $snapshots) {
            try {
                Restore-RegistryTreeSnapshot $entry.Path `
                    $entry.Snapshot
            } catch {
                $restoreErrors += "$($entry.Path) : $($_.Exception.Message)"
            }
        }
        try {
            if ($regValueExisted) {
                New-ItemProperty -Path $regApps -Name $AppName `
                    -Value "Software\$AppName\Capabilities" `
                    -PropertyType String -Force `
                    -ErrorAction Stop | Out-Null
            } elseif ((Test-Path $regApps) -and
                    @((Get-Item $regApps).GetValueNames()) `
                        -contains $AppName) {
                Remove-ItemProperty -Path $regApps -Name $AppName `
                    -Force -ErrorAction Stop
            }
        } catch {
            $restoreErrors += "$regApps : $($_.Exception.Message)"
        }
        if ($restoreErrors.Count -gt 0) {
            throw "Associations echouees ($failure) ET restauration registre echouee ($($restoreErrors -join ' ; '))."
        }
        throw "Associations echouees, registre restaure : $failure"
    }
    Write-Host 'Associations proposees sous HKCU (ProgID, capacites, RegisteredApplications, aucun defaut force).'
}

if ($WhatIfPreference) { $Apply = $false }
$DryRun = -not $Apply

function Write-Step([string]$Message) {
    if ($DryRun) { Write-Host "[DRY-RUN] $Message" }
    else { Write-Host "[APPLY]   $Message" }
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
$InstallDir = Resolve-InstallDir $InstallDir `
    (Join-Path $env:LOCALAPPDATA 'Programs\PandiaNeuf') $false

# Dossier deja occupe : seuls une copie Pandia au manifeste
# concordant ou des fichiers connus d'une installation
# interrompue peuvent etre repares. Fichier inconnu ou
# marqueur portable = refus, jamais fusion silencieuse.
if (Test-Path -LiteralPath $InstallDir -PathType Container) {
    $existingNames = @(Get-ChildItem -LiteralPath $InstallDir -Force |
        ForEach-Object { $_.Name })
    if ($existingNames -contains 'portable.txt') {
        throw "Refus : $InstallDir contient portable.txt, ce n'est pas un dossier d'installation. Rien modifie."
    }
    if ($existingNames.Count -gt 0) {
        $knownNames = @('PandiaNeuf.exe', 'libmpv-2.dll', 'panda.ico',
            'panda.png', 'LICENCES.txt', 'NOTICES-TIERS.txt',
            'uninstall.ps1', 'update.ps1', 'install-manifest.txt')
        $unknownNames = @($existingNames |
            Where-Object { $knownNames -notcontains $_ })
        if ($unknownNames.Count -gt 0) {
            $manifestOk = $false
            $manifestFile = Join-Path $InstallDir 'install-manifest.txt'
            if (Test-Path -LiteralPath $manifestFile -PathType Leaf) {
                $manifestText = Get-Content -LiteralPath $manifestFile -Raw
                $manifestOk = $manifestText -match '(?m)^app=PandiaNeuf\r?$' -and
                    $manifestText -match ('(?m)^install_dir=' +
                        [regex]::Escape($InstallDir) + '\r?$')
            }
            if (-not $manifestOk) {
                throw "Refus : $InstallDir contient deja des fichiers inconnus ($($unknownNames -join ', ')). Choisis un dossier vide ou un dossier parent. Rien modifie."
            }
        }
    }
}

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
Assert-ApplicationsKeyOwnership $InstallDir $RegisterAssociations.IsPresent
if ($RegisterAssociations) {
    # ProgID/capacites/RegisteredApplications etrangers :
    # refus ici, avant recherche des sources et copies.
    Assert-AssociationsOwnership $InstallDir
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
if ($exeDir -ieq $InstallDir -or
        $exeDir.StartsWith($InstallDir.TrimEnd('\') + '\',
            [System.StringComparison]::OrdinalIgnoreCase) -or
        $InstallDir.StartsWith($exeDir.TrimEnd('\') + '\',
            [System.StringComparison]::OrdinalIgnoreCase)) {
    throw "Refus : le paquet source et le dossier d'installation se recouvrent ($exeDir / $InstallDir). Rien modifie."
}
$libMpvSource = Find-SourceFile @($LibMpvName) (@($exeDir) + $searchDirs)
if ($null -eq $libMpvSource) {
    throw "$LibMpvName introuvable : libmpv embarquee obligatoire a cote de l'executable. Rien modifie."
}
$iconSource = Find-SourceFile @($IconName) (@($exeDir) + $searchDirs)
$iconB64Source = Find-SourceFile @($IconB64Name) (@($exeDir) + $searchDirs)
$pandaSource = Find-SourceFile @($PandaPngName) (@($exeDir) + $searchDirs)
$licencesSource = Find-SourceFile @($LicencesName) (@($exeDir) + $searchDirs)
$noticesSource = Find-SourceFile @($NoticesName) (@($exeDir) + $searchDirs)
# Mode paquet : les fichiers optionnels ne viennent que du paquet
# lui-meme, jamais d'un dossier voisin non verifie par les sommes.
if ($versionFile) {
    foreach ($var in @('iconSource', 'iconB64Source', 'pandaSource',
            'licencesSource', 'noticesSource')) {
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
        'uninstall.ps1', 'update.ps1', 'LICENCES.txt', 'NOTICES-TIERS.txt',
        'panda.ico.b64.txt', 'panda.ico', 'panda.png',
        'README.md', 'VERSION.txt', 'NOTES-VERSION.txt', 'portable.txt')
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
if ($null -ne $noticesSource) {
    $copies += @{ Source = $noticesSource; Dest = $NoticesName; Required = $false }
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
    if (-not $sumsByName.ContainsKey($NoticesName)) {
        throw "Paquet incomplet : $NoticesName absent de SHA256SUMS.txt, notices tierces obligatoires. Rien modifie."
    }
    if ((Test-Path -LiteralPath (Join-Path $exeDir 'NOTES-VERSION.txt') -PathType Leaf) -and
            -not $sumsByName.ContainsKey('NOTES-VERSION.txt')) {
        throw 'Integrite refusee : NOTES-VERSION.txt present dans le paquet mais absent de SHA256SUMS.txt. Rien modifie.'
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
foreach ($shortcut in $shortcuts) {
    Assert-ShortcutDestination $shortcut
    Assert-ExistingShortcutOwnership $shortcut $InstallDir $exeSource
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
if ($null -eq $noticesSource) {
    Write-Warning "$NoticesName absent du paquet : les notices des composants tiers ne seront pas installees."
}
if ($shortcuts.Count -gt 0) {
    Write-Step 'Preflight COM raccourcis (temporaire unique, AppUserModelID pose et relu, nettoye) avant toute copie : echec = refus avant modification.'
    Write-Step 'Propriete raccourcis existants verifiee (cible exacte installee ou source du paquet, sinon refus avant modification, jamais ecrase).'
}
Write-Step "Sonde d'ecriture bornee avant copies (temporaire unique cree et supprime dans chaque dossier destination demande : installation, Bureau/Menu demandes) : OneDrive/ACL/CFA bloquant = refus avant modification."
foreach ($shortcut in $shortcuts) {
    Write-Step "Raccourci $shortcut -> $(Join-Path $InstallDir $ExeName) (AppUserModelID $AppUserModelId, propriete System.AppUserModel.ID)"
}
if ($RegisterAssociations) {
    Write-Step "Enregistrer la cle Applications $ApplicationsKey (FriendlyAppName, DefaultIcon, shell\open\command, SupportedTypes complet) puis 'Ouvrir avec' sous HKCU (ProgID PandiaNeuf.Video/.Audio/.Playlist, capacites)."
    Write-Host '  Aucun defaut force : pas de UserChoice, pas de HKLM. Le choix par defaut se fait dans Parametres > Applications par defaut.'
} else {
    Write-Step "Enregistrer la cle Applications $ApplicationsKey (FriendlyAppName, DefaultIcon, shell\open\command) SANS SupportedTypes ni NoOpenWith : Jump List visible par enregistrement automatique Microsoft du type lu, associations non forcees (un SupportedTypes vide ou complet deja enregistre serait conserve tel quel, aucun type ajoute ni retire)."
    Write-Host '  Associations : non demandees (-RegisterAssociations pour les proposer, jamais forcees). Aucun UserChoice, aucun defaut force.'
}
Write-Host '  Cle Applications etrangere ou partielle incoherente : refus avant modification (propriete stricte, snapshot/restauration en echec d ecriture).'
if ($RegisterAssociations) {
    Write-Host '  Associations : ProgID/capacites/RegisteredApplications etrangers refuses avant les copies (propriete stricte), snapshot recursif avant ecriture, restauration en cas d echec.'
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

# Preflight COM complet avant toute copie : aide
# compilee, raccourci temporaire unique, identifiant
# pose et relu, temporaire nettoye. Si quoi que ce
# soit echoue, rien n'est encore modifie.
if ($shortcuts.Count -gt 0) {
    Test-ShortcutAppIdPreflight $exeSource
}
# Sondes destinations bornees + reverification des
# proprietes au plus pres des copies : tout echec ici
# refuse avant la moindre copie.
Test-DestinationWritable $InstallDir "dossier d'installation" $true
$probedDirs = @{}
foreach ($shortcut in $shortcuts) {
    $shortcutDir = Split-Path -Parent $shortcut
    if (-not $probedDirs.ContainsKey($shortcutDir)) {
        $probedDirs[$shortcutDir] = $true
        Test-DestinationWritable $shortcutDir "raccourci $shortcut" $false
    }
    Assert-ExistingShortcutOwnership $shortcut $InstallDir $exeSource
}
Assert-ApplicationsKeyOwnership $InstallDir $RegisterAssociations.IsPresent
if ($RegisterAssociations) {
    Assert-AssociationsOwnership $InstallDir
}
Assert-UninstallEntryOwnership $InstallDir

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
$iconPath = if (Test-Path -LiteralPath $iconDest) { $iconDest } else { $exeDest }
$iconLocation = "$iconPath,0"
if ($shortcuts.Count -gt 0) {
    $shell = New-Object -ComObject WScript.Shell
    foreach ($shortcut in $shortcuts) {
        # Reverifie au plus pres de l'ecriture (lien apparu
        # entre preflight et copie : refuse, pas suivi).
        Assert-ExistingShortcutOwnership $shortcut $InstallDir $exeSource
        $link = $shell.CreateShortcut($shortcut)
        $link.TargetPath = $exeDest
        $link.WorkingDirectory = $InstallDir
        $link.IconLocation = $iconLocation
        $link.Description = 'Lecteur multimedia Pandia'
        $link.Save()
        # Meme identite que le processus (Jump List/recents
        # rattaches a Pandia installe), posee puis relue ;
        # echec = erreur franche, pas de raccourci muet.
        Set-ShortcutAppUserModelId $shortcut
        Write-Host "Raccourci cree : $shortcut (AppUserModelID $AppUserModelId)"
    }
}

# Cle Applications toujours synchronisee (Jump List
# sans associations forcees, voir en-tete) ; avec
# associations, SupportedTypes complet en plus.
Write-ApplicationsRegistration $InstallDir $iconPath $RegisterAssociations.IsPresent

if ($RegisterAssociations) {
    Write-AssociationsRegistration $InstallDir $iconPath
}

$manifestPath = Assert-InsideInstallDir (Join-Path $InstallDir 'install-manifest.txt') $InstallDir
$manifestLines = @(
    "app=$AppName"
    "version=$Version"
    "install_dir=$InstallDir"
) + ($copies | ForEach-Object { "file=$($_.Dest)" }) +
    $(if ($null -eq $iconSource -and $null -ne $iconB64Source) { @("file=$IconName") } else { @() }) +
    @('file=install-manifest.txt')
Set-Content -LiteralPath $manifestPath -Value $manifestLines -Encoding UTF8
Write-Host "Manifeste ecrit : $manifestPath"
Register-InstalledAppEntry $Version $iconLocation
Write-Host "Installation terminee : $exeDest"
