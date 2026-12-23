//! Cœur vérifiable de l'installateur unique Pandia.
//!
//! Format du fichier `Pandia-Setup-<version>.exe` produit par
//! `packaging/package.ps1 -Setup` :
//!
//! ```text
//! [souche pandia-setup.exe][charge utile][pied 56 octets]
//! pied = magie "PANDIA-SETUP-V1\0" (16) + longueur charge utile
//!        u64 petit-boutiste (8) + SHA-256 de la charge utile (32)
//! charge utile = entrées [nom_len u16][nom][data_len u64][data]
//! ```
//!
//! La charge utile est exactement le paquet assemblé par
//! `package.ps1` (liste blanche fermée ci-dessous, `VERSION.txt`
//! et `SHA256SUMS.txt` compris). Vérification avant toute
//! modification : empreinte du pied, liste blanche, doublons,
//! puis chaque fichier contre `SHA256SUMS.txt`. C'est une
//! protection contre la corruption, pas une signature : la
//! signature Authenticode reste à faire (dite dans le rapport).
//!
//! Aucune dépendance : SHA-256 est implémenté ici (vecteurs de
//! test officiels dans les tests) plutôt qu'ajouter une crate à
//! une souche qui doit rester légère.

use std::cmp::Ordering;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Magie du pied de charge utile, partagée avec `package.ps1`
/// (garde par test dans `../src/install.rs`).
pub const PAYLOAD_MAGIC: &[u8; 16] = b"PANDIA-SETUP-V1\0";
/// Taille du pied : magie + longueur + empreinte.
pub const FOOTER_LEN: usize = 16 + 8 + 32;
/// Liste blanche fermée des fichiers du paquet, dans l'ordre
/// d'écriture de `package.ps1`. Tout autre nom = refus.
pub const PAYLOAD_FILES: &[&str] = &[
    "PandiaNeuf.exe",
    "libmpv-2.dll",
    "install.ps1",
    "uninstall.ps1",
    "update.ps1",
    "LICENCES.txt",
    "NOTICES-TIERS.txt",
    "NOTES-VERSION.txt",
    "panda.ico.b64.txt",
    "README.md",
    "VERSION.txt",
    "SHA256SUMS.txt",
];
/// Bornes de bon sens : un paquet réel fait ~140 Mo (libmpv),
/// rien ne justifie davantage ; au-delà, refus propre.
pub const MAX_PAYLOAD_LEN: u64 = 1_073_741_824; // 1 Gio
pub const MAX_ENTRY_LEN: u64 = 536_870_912; // 512 Mio
/// Nom de l'icône décodée dans le dossier temporaire de la
/// souche. Volontairement différent de `panda.ico` : ce nom-là
/// est un fichier du paquet aux yeux d'`install.ps1`, qui
/// exigerait alors son empreinte dans `SHA256SUMS.txt` (absente,
/// le paquet ne contient que `panda.ico.b64.txt`) et refuserait
/// l'installation. `panda-setup.ico` est ignoré des scripts,
/// qui décodent eux-mêmes le base64 vérifié.
pub const SETUP_ICON_NAME: &str = "panda-setup.ico";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PayloadEntry {
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Payload {
    pub version: String,
    pub entries: Vec<PayloadEntry>,
}

impl Payload {
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.entries
            .iter()
            .find(|e| e.name == name)
            .map(|e| e.data.as_slice())
    }
}

/// Encode une charge utile (utilisé par les tests et par la
/// preuve locale ; la production passe par `package.ps1`, même
/// format, garde croisée par les tests des deux côtés).
pub fn encode_payload(entries: &[PayloadEntry]) -> Vec<u8> {
    let mut out = Vec::new();
    for entry in entries {
        out.extend_from_slice(&(entry.name.len() as u16).to_le_bytes());
        out.extend_from_slice(entry.name.as_bytes());
        out.extend_from_slice(&(entry.data.len() as u64).to_le_bytes());
        out.extend_from_slice(&entry.data);
    }
    out
}

/// Annexe charge utile + pied à une souche.
pub fn append_payload(stub: &[u8], entries: &[PayloadEntry]) -> Vec<u8> {
    let payload = encode_payload(entries);
    let mut out = Vec::with_capacity(stub.len() + payload.len() + FOOTER_LEN);
    out.extend_from_slice(stub);
    out.extend_from_slice(&payload);
    out.extend_from_slice(PAYLOAD_MAGIC);
    out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    out.extend_from_slice(&sha256(&payload));
    out
}

/// Vérifie et décode la charge utile annexée à `file_bytes`.
/// Toute anomalie = `Err` explicite, rien n'est extrait.
pub fn decode_payload(file_bytes: &[u8]) -> Result<Payload, String> {
    if file_bytes.len() < FOOTER_LEN {
        return Err("fichier trop court : charge utile absente".into());
    }
    let footer = &file_bytes[file_bytes.len() - FOOTER_LEN..];
    if &footer[..16] != PAYLOAD_MAGIC {
        return Err(
            "charge utile absente : ce fichier n'est pas un installateur Pandia complet"
                .into(),
        );
    }
    let payload_len = u64::from_le_bytes(footer[16..24].try_into().unwrap());
    if payload_len == 0 || payload_len > MAX_PAYLOAD_LEN {
        return Err(format!("longueur de charge utile invalide : {payload_len}"));
    }
    let payload_len = payload_len as usize;
    let payload_start = file_bytes
        .len()
        .checked_sub(FOOTER_LEN + payload_len)
        .ok_or("charge utile tronquée : longueur supérieure au fichier")?;
    if payload_start == 0 {
        return Err("souche absente avant la charge utile".into());
    }
    let payload = &file_bytes[payload_start..payload_start + payload_len];
    if sha256(payload).as_slice() != &footer[24..56] {
        return Err(
            "empreinte de la charge utile différente : fichier corrompu, installation refusée"
                .into(),
        );
    }
    let entries = parse_entries(payload)?;
    verify_entries(&entries)?;
    let version = parse_version_txt(entries_get(&entries, "VERSION.txt"))?;
    Ok(Payload { version, entries })
}

fn entries_get<'a>(entries: &'a [PayloadEntry], name: &str) -> &'a [u8] {
    entries
        .iter()
        .find(|e| e.name == name)
        .map(|e| e.data.as_slice())
        .unwrap_or(&[])
}

fn parse_entries(payload: &[u8]) -> Result<Vec<PayloadEntry>, String> {
    let mut entries = Vec::new();
    let mut pos = 0usize;
    while pos < payload.len() {
        if entries.len() >= PAYLOAD_FILES.len() {
            return Err("trop d'entrées dans la charge utile".into());
        }
        let name_len = read_u16(payload, &mut pos)? as usize;
        if name_len == 0 || name_len > 64 {
            return Err(format!("nom d'entrée invalide : {name_len} octets"));
        }
        let name_bytes = read_slice(payload, &mut pos, name_len)?;
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| "nom d'entrée non UTF-8".to_string())?
            .to_string();
        // Liste blanche exacte : aucun chemin, aucun séparateur,
        // aucun nom inconnu ne peut sortir de la charge utile.
        if !PAYLOAD_FILES.contains(&name.as_str()) {
            return Err(format!("fichier hors liste blanche dans la charge utile : {name}"));
        }
        if entries.iter().any(|e: &PayloadEntry| e.name == name) {
            return Err(format!("fichier en double dans la charge utile : {name}"));
        }
        let data_len = read_u64(payload, &mut pos)?;
        if data_len == 0 || data_len > MAX_ENTRY_LEN {
            return Err(format!("taille invalide pour {name} : {data_len}"));
        }
        let data = read_slice(payload, &mut pos, data_len as usize)?.to_vec();
        entries.push(PayloadEntry { name, data });
    }
    for required in PAYLOAD_FILES {
        if !entries.iter().any(|e| e.name == *required) {
            return Err(format!("fichier manquant dans la charge utile : {required}"));
        }
    }
    Ok(entries)
}

fn read_u16(bytes: &[u8], pos: &mut usize) -> Result<u16, String> {
    let slice = read_slice(bytes, pos, 2)?;
    Ok(u16::from_le_bytes(slice.try_into().unwrap()))
}

fn read_u64(bytes: &[u8], pos: &mut usize) -> Result<u64, String> {
    let slice = read_slice(bytes, pos, 8)?;
    Ok(u64::from_le_bytes(slice.try_into().unwrap()))
}

fn read_slice<'a>(bytes: &'a [u8], pos: &mut usize, len: usize) -> Result<&'a [u8], String> {
    let end = pos
        .checked_add(len)
        .filter(|end| *end <= bytes.len())
        .ok_or("charge utile tronquée en pleine entrée")?;
    let slice = &bytes[*pos..end];
    *pos = end;
    Ok(slice)
}

/// Chaque fichier (sauf `SHA256SUMS.txt` lui-même) doit figurer
/// dans `SHA256SUMS.txt` avec l'empreinte exacte de son contenu,
/// et réciproquement : aucune ligne orpheline ni doublon.
fn verify_entries(entries: &[PayloadEntry]) -> Result<(), String> {
    let sums = std::str::from_utf8(entries_get(entries, "SHA256SUMS.txt"))
        .map_err(|_| "SHA256SUMS.txt non UTF-8".to_string())?;
    let mut seen: Vec<&str> = Vec::new();
    for line in sums.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let (hash, name) = line
            .split_once("  ")
            .ok_or_else(|| format!("ligne SHA256SUMS.txt illisible : {line}"))?;
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("empreinte illisible pour {name}"));
        }
        if seen.contains(&name) {
            return Err(format!("doublon dans SHA256SUMS.txt : {name}"));
        }
        seen.push(name);
        let data = entries
            .iter()
            .find(|e| e.name == name)
            .map(|e| e.data.as_slice())
            .ok_or_else(|| format!("fichier listé dans SHA256SUMS.txt mais absent : {name}"))?;
        if hex(&sha256(data)) != hash.to_ascii_lowercase() {
            return Err(format!(
                "empreinte différente pour {name} : fichier corrompu, installation refusée"
            ));
        }
    }
    for entry in entries {
        if entry.name != "SHA256SUMS.txt" && !seen.contains(&entry.name.as_str()) {
            return Err(format!(
                "fichier absent de SHA256SUMS.txt : {}",
                entry.name
            ));
        }
    }
    Ok(())
}

/// `VERSION.txt` du paquet : première ligne `PandiaNeuf X.Y.Z`.
pub fn parse_version_txt(bytes: &[u8]) -> Result<String, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "VERSION.txt non UTF-8".to_string())?;
    let first = text.lines().next().unwrap_or("").trim();
    let version = first
        .strip_prefix("PandiaNeuf ")
        .ok_or_else(|| format!("VERSION.txt inattendu : {first}"))?
        .trim()
        .to_string();
    Version::parse(&version)
        .ok_or_else(|| format!("version du paquet illisible : {version}"))?;
    Ok(version)
}

/// Version du manifeste d'installation existante
/// (`version=X.Y.Z`, écrit par `install.ps1`/`update.ps1`).
pub fn parse_manifest_version(text: &str) -> Option<String> {
    for line in text.lines() {
        if let Some(value) = line.trim().strip_prefix("version=") {
            let value = value.trim();
            if Version::parse(value).is_some() {
                return Some(value.to_string());
            }
            return None;
        }
    }
    None
}

/// Version sémantique minimale de la souche (comparaison seule ;
/// la logique complète vit dans `../src/install.rs`, la souche
/// ne doit pas tirer Slint pour comparer deux numéros).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub core: [u64; 3],
    pub prerelease: Vec<String>,
    pub build: Vec<String>,
}

impl Version {
    pub fn parse(text: &str) -> Option<Version> {
        let text = text.trim().strip_prefix(['v', 'V']).unwrap_or(text.trim());
        let (text, build) = match text.split_once('+') {
            Some((core, build)) if !build.is_empty() => (core, Some(build)),
            Some(_) => return None,
            None => (text, None),
        };
        let mut build_ids = Vec::new();
        if let Some(build) = build {
            for id in build.split('.') {
                if id.is_empty()
                    || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                {
                    return None;
                }
                build_ids.push(id.to_string());
            }
        }
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let parts: Vec<&str> = core.split('.').collect();
        if parts.len() != 3 {
            return None;
        }
        let mut nums = [0u64; 3];
        for (slot, part) in nums.iter_mut().zip(&parts) {
            // Semver strict : pas de zéro de tête (01.0.0 refusé).
            if part.is_empty()
                || !part.bytes().all(|b| b.is_ascii_digit())
                || (part.len() > 1 && part.starts_with('0'))
            {
                return None;
            }
            *slot = part.parse().ok()?;
        }
        let mut prerelease = Vec::new();
        if let Some(pre) = pre {
            if pre.is_empty() {
                return None;
            }
            for id in pre.split('.') {
                if id.is_empty()
                    || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    // Identifiant numérique de préversion : pas
                    // de zéro de tête non plus (beta.01 refusé).
                    || (id.len() > 1
                        && id.starts_with('0')
                        && id.bytes().all(|b| b.is_ascii_digit()))
                {
                    return None;
                }
                prerelease.push(id.to_string());
            }
        }
        Some(Version { core: nums, prerelease, build: build_ids })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core.cmp(&other.core).then_with(|| {
            match (self.prerelease.is_empty(), other.prerelease.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => {
                    for (a, b) in self.prerelease.iter().zip(&other.prerelease) {
                        let ord = cmp_pre_id(a, b);
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                    self.prerelease.len().cmp(&other.prerelease.len())
                }
            }
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Égalité exacte de version, préversion et métadonnées de
/// construction comprises : la souche et sa charge utile
/// doivent porter exactement le même numéro (0.1.0-beta.1
/// n'est pas 0.1.0, même cœur).
pub fn versions_exactly_equal(a: &str, b: &str) -> bool {
    match (Version::parse(a), Version::parse(b)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

fn cmp_pre_id(a: &str, b: &str) -> Ordering {
    match (a.parse::<u64>(), b.parse::<u64>()) {
        (Ok(x), Ok(y)) => x.cmp(&y),
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => a.cmp(b),
    }
}

/// Ce que l'installateur doit faire selon l'existant.
/// Jamais de retour en arrière silencieux, jamais d'écrasement
/// d'une installation à la version illisible.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SetupAction {
    /// Aucune installation détectée.
    Install,
    /// Version installée strictement inférieure : mise à niveau
    /// par `update.ps1` (sauvegarde + rollback).
    Update { from: String },
    /// Même version : réinstallation/réparation par
    /// `install.ps1`, dite comme telle à l'écran.
    Reinstall,
    /// Version installée supérieure : refus propre.
    RefuseDowngrade { from: String },
    /// Manifeste présent mais version illisible : refus propre,
    /// on ne devine pas par-dessus une installation inconnue.
    RefuseUnknown,
}

/// État réel du manifeste existant. Absent et illisible sont
/// deux choses différentes : absent (et dossier vide ou absent)
/// = installation neuve ; présent mais illisible (permission,
/// UTF-8 cassé, dossier à la place du fichier) = refus, jamais
/// un écrasement deviné par-dessus une installation inconnue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ManifestState {
    Absent,
    Present(String),
    Unreadable,
}

pub fn decide_action(
    package_version: &str,
    manifest_text: Option<&str>,
) -> SetupAction {
    let state = match manifest_text {
        Some(text) => ManifestState::Present(text.to_string()),
        None => ManifestState::Absent,
    };
    decide_action_state(package_version, &state, false)
}

/// `install_dir_nonempty` : le dossier d'installation contient
/// déjà des fichiers alors que le manifeste est absent
/// (installation partielle ou dossier étranger) : refus propre
/// plutôt qu'écrasement, sauf désinstallation qui nettoie.
pub fn decide_action_state(
    package_version: &str,
    manifest: &ManifestState,
    install_dir_nonempty: bool,
) -> SetupAction {
    let manifest = match manifest {
        ManifestState::Absent => {
            return if install_dir_nonempty {
                SetupAction::RefuseUnknown
            } else {
                SetupAction::Install
            };
        }
        ManifestState::Unreadable => return SetupAction::RefuseUnknown,
        ManifestState::Present(text) => text,
    };
    let Some(installed) = parse_manifest_version(manifest) else {
        return SetupAction::RefuseUnknown;
    };
    let (Some(package), Some(current)) =
        (Version::parse(package_version), Version::parse(&installed))
    else {
        return SetupAction::RefuseUnknown;
    };
    match package.cmp(&current) {
        Ordering::Greater => SetupAction::Update { from: installed },
        Ordering::Equal => SetupAction::Reinstall,
        Ordering::Less => SetupAction::RefuseDowngrade { from: installed },
    }
}

/// Phase visible de la fenêtre d'installation. Le pied de
/// fenêtre est une fonction pure de cette phase : « Lancer
/// Pandia » n'existe à l'écran qu'après une installation,
/// mise à jour ou réinstallation réussie et vérifiée, jamais
/// avant, pendant, après un échec ou après une désinstallation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupFooterPhase {
    Ready,
    Running,
    Failed,
    Succeeded,
}

/// Boutons visibles dans le pied de fenêtre pour une phase.
/// Avant le succès : Annuler/Fermer + action principale.
/// Après un succès d'installation : Fermer + Lancer Pandia,
/// l'action principale occupant le même emplacement de droite.
/// Après un succès de désinstallation : Fermer seul, à droite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SetupFooter {
    pub launch_visible: bool,
    pub action_visible: bool,
    pub cancel_visible: bool,
    /// Emplacement (x, largeur) à 96 dpi du bouton
    /// Annuler/Fermer : secondaire à gauche, sauf quand il est
    /// seul après une désinstallation, alors principal à droite.
    pub cancel_geometry: (i32, i32),
    /// Emplacement (x, largeur) à 96 dpi du bouton principal
    /// de droite (Installer/Mettre à jour/Réinstaller, puis
    /// Lancer Pandia après le succès) : jamais de trou ni de
    /// saut visuel entre les phases.
    pub primary_geometry: (i32, i32),
}

pub fn setup_footer(phase: SetupFooterPhase, uninstall: bool) -> SetupFooter {
    let primary_geometry = (364, 220);
    match phase {
        SetupFooterPhase::Succeeded if uninstall => SetupFooter {
            launch_visible: false,
            action_visible: false,
            cancel_visible: true,
            cancel_geometry: primary_geometry,
            primary_geometry,
        },
        SetupFooterPhase::Succeeded => SetupFooter {
            launch_visible: true,
            action_visible: false,
            cancel_visible: true,
            cancel_geometry: (224, 128),
            primary_geometry,
        },
        SetupFooterPhase::Ready
        | SetupFooterPhase::Running
        | SetupFooterPhase::Failed => SetupFooter {
            launch_visible: false,
            action_visible: true,
            cancel_visible: true,
            cancel_geometry: (224, 128),
            primary_geometry,
        },
    }
}

/// Choix explicites de l'utilisateur. Défauts façon IINA :
/// menu Démarrer oui, Bureau non, associations non (jamais
/// forcées, opt-in seulement).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choices {
    pub associations: bool,
    pub desktop_shortcut: bool,
    pub start_menu_shortcut: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Choices {
            associations: false,
            desktop_shortcut: false,
            start_menu_shortcut: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Fenêtre panda monochrome avec les choix (double-clic).
    Gui,
    /// Sans fenêtre, choix par arguments (preuves, déploiement).
    Silent,
    /// Vérifie la charge utile puis sort, sans rien extraire.
    VerifyOnly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Args {
    pub mode: Mode,
    pub uninstall: bool,
    pub purge_data: bool,
    pub choices: Choices,
    /// Un choix raccourcis/associations a été passé
    /// explicitement : s'il ne peut pas être honoré (mise à
    /// niveau, désinstallation, vérification), refus propre
    /// plutôt qu'ignoré en silence.
    pub choices_explicit: bool,
    /// Dossier d'installation demandé (`/DIR=<chemin>`), brut :
    /// normalisé et validé par `normalize_install_dir` avant
    /// tout usage. `None` = dossier par défaut ou existant.
    pub install_dir: Option<String>,
    pub log_path: Option<String>,
}

impl Default for Args {
    fn default() -> Self {
        Args {
            mode: Mode::Gui,
            uninstall: false,
            purge_data: false,
            choices: Choices::default(),
            choices_explicit: false,
            install_dir: None,
            log_path: None,
        }
    }
}

/// Arguments façon installateur Windows, refus propre de tout
/// argument inconnu (jamais ignoré en silence).
pub fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<Args, String> {
    let mut parsed = Args::default();
    let mut seen: Vec<String> = Vec::new();
    for arg in args {
        let upper = arg.to_ascii_uppercase();
        let (key, value) = match upper.split_once('=') {
            Some((k, v)) => (k.to_string(), Some(v.to_string())),
            None => (upper.clone(), None),
        };
        // Aucun doublon, même identique : deux valeurs pour la
        // même option = intention ambiguë, refus propre.
        let canonical = match key.as_str() {
            "/S" | "/SILENT" | "--SILENT" => "/S",
            "/VERIFY" | "--VERIFY" => "/VERIFY",
            "/UNINSTALL" | "--UNINSTALL" => "/UNINSTALL",
            "/PURGE" | "--PURGE" => "/PURGE",
            "/DIR" | "/INSTALLDIR" | "--DIR" => "/DIR",
            other => other,
        };
        if seen.iter().any(|k| k == canonical) {
            return Err(format!("argument en double : {arg}"));
        }
        seen.push(canonical.to_string());
        let flag = |value: &Option<String>| -> Result<bool, String> {
            match value.as_deref() {
                None | Some("1") | Some("OUI") | Some("YES") | Some("TRUE") => Ok(true),
                Some("0") | Some("NON") | Some("NO") | Some("FALSE") => Ok(false),
                Some(other) => Err(format!("valeur invalide pour {key} : {other}")),
            }
        };
        match key.as_str() {
            // Les modes ne prennent aucune valeur : /S=0 ou
            // /VERIFY=0 ne doivent jamais lancer le mode
            // inverse de ce qui est écrit, refus propre.
            "/S" | "/SILENT" | "--SILENT" => {
                if value.is_some() {
                    return Err(format!("{key} ne prend pas de valeur (pas de /S=0)"));
                }
                parsed.mode = Mode::Silent;
            }
            "/VERIFY" | "--VERIFY" => {
                if value.is_some() {
                    return Err(format!("{key} ne prend pas de valeur (pas de /VERIFY=0)"));
                }
                parsed.mode = Mode::VerifyOnly;
            }
            "/UNINSTALL" | "--UNINSTALL" => parsed.uninstall = flag(&value)?,
            "/PURGE" | "--PURGE" => parsed.purge_data = flag(&value)?,
            "/ASSOCIATIONS" => {
                parsed.choices.associations = flag(&value)?;
                parsed.choices_explicit = true;
            }
            "/DESKTOP" => {
                parsed.choices.desktop_shortcut = flag(&value)?;
                parsed.choices_explicit = true;
            }
            "/STARTMENU" => {
                parsed.choices.start_menu_shortcut = flag(&value)?;
                parsed.choices_explicit = true;
            }
            "/DIR" | "/INSTALLDIR" | "--DIR" => {
                let raw = arg
                    .split_once('=')
                    .map(|(_, v)| v.to_string())
                    .filter(|v| !v.trim().is_empty())
                    .ok_or("usage : /DIR=<dossier>")?;
                // Validé dès l'analyse : un chemin refusé ne
                // doit jamais atteindre l'extraction.
                normalize_install_dir(&raw)?;
                parsed.install_dir = Some(raw);
            }
            "/LOG" => {
                // Le chemin garde sa casse d'origine.
                let raw = arg
                    .split_once('=')
                    .map(|(_, v)| v.to_string())
                    .filter(|v| !v.is_empty())
                    .ok_or("usage : /LOG=<chemin>")?;
                parsed.log_path = Some(raw);
            }
            _ => return Err(format!("argument inconnu : {arg}")),
        }
    }
    if seen.iter().any(|k| k == "/S") && seen.iter().any(|k| k == "/VERIFY") {
        return Err("/S et /VERIFY sont incompatibles".into());
    }
    if parsed.purge_data && !parsed.uninstall {
        return Err("/PURGE exige /UNINSTALL".into());
    }
    if parsed.mode == Mode::VerifyOnly && parsed.uninstall {
        return Err("/VERIFY et /UNINSTALL sont incompatibles".into());
    }
    if parsed.mode == Mode::VerifyOnly && parsed.choices_explicit {
        return Err("choix d'installation incompatibles avec /VERIFY".into());
    }
    if parsed.mode == Mode::VerifyOnly && parsed.purge_data {
        return Err("/VERIFY et /PURGE sont incompatibles".into());
    }
    if parsed.mode == Mode::VerifyOnly && parsed.install_dir.is_some() {
        return Err("choix du dossier incompatible avec /VERIFY".into());
    }
    Ok(parsed)
}


/// Normalise le dossier d'installation choisi par
/// l'utilisateur, façon installateurs Windows sobres
/// (Inno Setup / NSIS) : le champ montre toujours le dossier
/// exact, et choisir un dossier parent y ajoute `PandiaNeuf`
/// pour ne jamais répandre les fichiers dans un dossier
/// partagé. Installation par utilisateur sans administrateur :
/// disque local uniquement, jamais réseau, jamais racine,
/// jamais dossier système. Le script revérifie ensuite
/// l'écriture réelle et les liens (reparse points) avant de
/// copier quoi que ce soit.
pub fn normalize_install_dir(input: &str) -> Result<String, String> {
    let mut text = input.trim().replace('/', "\\");
    if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        text = text[1..text.len() - 1].trim().to_string();
    }
    if text.is_empty() {
        return Err("dossier d'installation vide".into());
    }
    if text.starts_with("\\\\") {
        return Err(
            "dossier réseau refusé : choisis un disque local de cet ordinateur".into(),
        );
    }
    let bytes = text.as_bytes();
    if bytes.len() < 3
        || !bytes[0].is_ascii_alphabetic()
        || bytes[1] != b':'
        || bytes[2] != b'\\'
    {
        return Err(
            "dossier d'installation absolu attendu, par exemple D:\\Applications"
                .into(),
        );
    }
    if text.chars().any(|c| {
        c.is_control() || matches!(c, '<' | '>' | '"' | '|' | '?' | '*')
    }) {
        return Err("dossier d'installation contenant un caractère interdit".into());
    }
    let drive = (bytes[0] as char).to_ascii_uppercase();
    let mut segments: Vec<String> = Vec::new();
    for segment in text[3..].split('\\') {
        if segment.is_empty() {
            continue;
        }
        if segment == "." || segment == ".." {
            return Err("dossier d'installation contenant . ou .. refusé".into());
        }
        if segment.ends_with('.') || segment.ends_with(' ') {
            return Err(format!(
                "nom de dossier Windows invalide : {segment}"
            ));
        }
        let stem = segment
            .split('.')
            .next()
            .unwrap_or(segment)
            .to_ascii_uppercase();
        if matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL"
                | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6"
                | "COM7" | "COM8" | "COM9" | "LPT1" | "LPT2" | "LPT3"
                | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
        ) {
            return Err(format!("nom de dossier réservé par Windows : {segment}"));
        }
        segments.push(segment.to_string());
    }
    if let Some(first) = segments.first() {
        let first_lower = first.to_ascii_lowercase();
        if matches!(
            first_lower.as_str(),
            "windows"
                | "program files"
                | "program files (x86)"
                | "programdata"
                | "system volume information"
                | "$recycle.bin"
                | "recovery"
        ) {
            return Err(
                "dossier système refusé : Pandia s'installe pour ton compte, sans administrateur"
                    .into(),
            );
        }
    }
    if segments
        .last()
        .is_none_or(|last| !last.eq_ignore_ascii_case("PandiaNeuf"))
    {
        segments.push("PandiaNeuf".to_string());
    } else if let Some(last) = segments.last_mut() {
        *last = "PandiaNeuf".to_string();
    }
    let normalized = format!("{drive}:\\{}", segments.join("\\"));
    if normalized.chars().count() > 240 {
        return Err("dossier d'installation trop long".into());
    }
    Ok(normalized)
}

/// Égalité de dossiers Windows : casse et barre finale
/// indifférentes, jamais de comparaison de préfixe.
pub fn same_install_dir(a: &str, b: &str) -> bool {
    let clean = |path: &str| {
        path.trim()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_ascii_lowercase()
    };
    !clean(a).is_empty() && clean(a) == clean(b)
}

/// Refuse les choix explicites que l'action ne peut pas
/// honorer : `update.ps1` conserve raccourcis et associations
/// existants, `uninstall.ps1` ne crée rien. Les ignorer en
/// silence ferait croire à un réglage appliqué.
pub fn validate_choices(action: &SetupAction, args: &Args) -> Result<(), String> {
    if !args.choices_explicit {
        return Ok(());
    }
    if args.uninstall {
        return Err(
            "choix /ASSOCIATIONS, /DESKTOP, /STARTMENU sans objet en désinstallation : refusés plutôt qu'ignorés"
                .into(),
        );
    }
    if matches!(action, SetupAction::Update { .. }) {
        return Err(
            "mise à niveau : raccourcis et associations existants sont conservés, choix /ASSOCIATIONS, /DESKTOP, /STARTMENU refusés plutôt qu'ignorés (les changer après, depuis Pandia ou en réinstallant)"
                .into(),
        );
    }
    Ok(())
}

/// Plan d'exécution du script embarqué, en données : la souche
/// lance PowerShell système en fenêtre cachée sur le script
/// extrait et vérifié. Aucun droit administrateur, aucun
/// processus arrêté (les scripts refusent si Pandia tourne).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptPlan {
    pub script_name: &'static str,
    pub arguments: Vec<String>,
}

pub fn script_plan(
    action: &SetupAction,
    uninstall: bool,
    purge_data: bool,
    choices: Choices,
    staging_dir: &str,
    version: &str,
    install_dir: &str,
) -> Option<ScriptPlan> {
    if uninstall {
        let mut arguments = vec![
            "-Apply".into(),
            "-Yes".into(),
            "-InstallDir".into(),
            install_dir.to_string(),
        ];
        if purge_data {
            arguments.push("-PurgeData".into());
        }
        return Some(ScriptPlan { script_name: "uninstall.ps1", arguments });
    }
    match action {
        SetupAction::Install | SetupAction::Reinstall => {
            let mut arguments = vec![
                "-Apply".into(),
                "-Yes".into(),
                "-SourceDir".into(),
                staging_dir.to_string(),
                "-Version".into(),
                version.to_string(),
                "-InstallDir".into(),
                install_dir.to_string(),
            ];
            if choices.associations {
                arguments.push("-RegisterAssociations".into());
            }
            if !choices.desktop_shortcut {
                arguments.push("-NoDesktopShortcut".into());
            }
            if !choices.start_menu_shortcut {
                arguments.push("-NoStartMenuShortcut".into());
            }
            Some(ScriptPlan { script_name: "install.ps1", arguments })
        }
        SetupAction::Update { .. } => Some(ScriptPlan {
            script_name: "update.ps1",
            arguments: vec![
                "-Apply".into(),
                "-Yes".into(),
                "-SourceDir".into(),
                staging_dir.to_string(),
                "-InstallDir".into(),
                install_dir.to_string(),
            ],
        }),
        SetupAction::RefuseDowngrade { .. } | SetupAction::RefuseUnknown => None,
    }
}

/// Extrait la charge utile vérifiée dans un dossier temporaire
/// sous `temp` (testable hors Windows : le staging réel, icône
/// comprise, est prouvé par les tests).
/// neuf et unique. Fichiers créés en `create_new` : aucun
/// écrasement, aucun lien suivi. Toute erreur nettoie ce qui
/// a déjà été extrait : aucun staging partiel abandonné.
pub fn extract_staging(payload: &Payload, temp: &Path) -> Result<PathBuf, String> {
    let pid = std::process::id();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut staging = None;
    for attempt in 0..100u32 {
        let candidate = temp.join(format!("PandiaSetup-{pid}-{stamp}-{attempt}"));
        match std::fs::create_dir(&candidate) {
            Ok(()) => {
                staging = Some(candidate);
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("dossier temporaire impossible : {error}")),
        }
    }
    let staging = staging.ok_or("dossier temporaire unique introuvable")?;
    let result = extract_into(payload, &staging);
    match result {
        Ok(()) => Ok(staging),
        Err(error) => {
            if let Err(cleanup) = cleanup_staging(&staging, payload) {
                return Err(format!("{error} ; nettoyage partiel : {cleanup}"));
            }
            Err(error)
        }
    }
}

fn extract_into(payload: &Payload, staging: &Path) -> Result<(), String> {
    for entry in &payload.entries {
        let path = staging.join(&entry.name);
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| format!("extraction de {} impossible : {e}", entry.name))?;
        file.write_all(&entry.data)
            .and_then(|()| file.flush())
            .map_err(|e| format!("écriture de {} impossible : {e}", entry.name))?;
    }
    // Icône panda détourée pour la fenêtre, décodée du base64
    // vérifié (commentaires `#` du fichier versionné compris)
    // et validée entièrement : un échec ici refuse avant
    // toute modification plutôt qu'une fenêtre sans panda.
    // Nom `panda-setup.ico`, jamais `panda.ico` : voir
    // SETUP_ICON_NAME (piège SHA256SUMS d'install.ps1).
    let encoded = payload
        .get("panda.ico.b64.txt")
        .ok_or("panda.ico.b64.txt absent de la charge utile")?;
    let text = std::str::from_utf8(encoded)
        .map_err(|_| "panda.ico.b64.txt non UTF-8".to_string())?;
    let ico = decode_base64(text)
        .map_err(|e| format!("icône panda illisible : {e}"))?;
    validate_ico(&ico).map_err(|e| format!("icône panda invalide : {e}"))?;
    let mut icon = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(staging.join(SETUP_ICON_NAME))
        .map_err(|e| format!("extraction de l'icône impossible : {e}"))?;
    icon.write_all(&ico)
        .and_then(|()| icon.flush())
        .map_err(|e| format!("écriture de l'icône impossible : {e}"))?;
    Ok(())
}

/// Nettoyage borné du dossier temporaire de cette exécution :
/// fichiers connus seulement, puis le dossier s'il est vide.
/// Un reste inconnu est une erreur dite, pas un succès muet.
pub fn cleanup_staging(staging: &Path, payload: &Payload) -> Result<(), String> {
    let mut errors = Vec::new();
    for entry in &payload.entries {
        match std::fs::remove_file(staging.join(&entry.name)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => errors.push(format!("{} : {error}", entry.name)),
        }
    }
    match std::fs::remove_file(staging.join(SETUP_ICON_NAME)) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => errors.push(format!("{SETUP_ICON_NAME} : {error}")),
    }
    if errors.is_empty() {
        std::fs::remove_dir(staging).map_err(|error| {
            format!(
                "dossier temporaire conservé {} : {error}",
                staging.display()
            )
        })?;
        Ok(())
    } else {
        Err(format!(
            "nettoyage temporaire incomplet dans {} : {}",
            staging.display(),
            errors.join(" ; ")
        ))
    }
}


/// Décodeur base64 minimal pour l'icône panda embarquée
/// (`panda.ico.b64.txt`), sans dépendance. Rejette tout
/// caractère hors alphabet et toute longueur impossible.
pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    fn value(byte: u8) -> Result<u32, String> {
        match byte {
            b'A'..=b'Z' => Ok(u32::from(byte - b'A')),
            b'a'..=b'z' => Ok(u32::from(byte - b'a') + 26),
            b'0'..=b'9' => Ok(u32::from(byte - b'0') + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            other => Err(format!("caractère base64 invalide : {:?}", other as char)),
        }
    }
    // Le fichier versionné porte des lignes de commentaire
    // `#` en tête : elles sont retirées ligne par ligne, tout
    // autre `#` reste une erreur franche.
    let mut compact: Vec<u8> = Vec::new();
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        compact.extend(line.bytes().filter(|b| !b.is_ascii_whitespace()));
    }
    if compact.len() % 4 != 0 {
        return Err("longueur base64 non multiple de 4".into());
    }
    let padding = compact.iter().rev().take_while(|&&b| b == b'=').count();
    if padding > 2 {
        return Err("remplissage base64 excessif".into());
    }
    let mut out = Vec::with_capacity(compact.len() / 4 * 3);
    for (index, chunk) in compact.chunks_exact(4).enumerate() {
        let last = (index + 1) * 4 == compact.len();
        let mut acc: u32 = 0;
        for (position, &byte) in chunk.iter().enumerate() {
            acc <<= 6;
            if byte == b'=' {
                if !last || position < 2 {
                    return Err("remplissage base64 mal placé".into());
                }
            } else {
                acc |= value(byte)?;
            }
        }
        out.push((acc >> 16) as u8);
        if !(last && padding == 2) {
            out.push((acc >> 8) as u8);
        }
        if !(last && padding >= 1) {
            out.push(acc as u8);
        }
    }
    Ok(out)
}

/// Validation complète d'un ICO : en-tête, nombre d'images
/// borné, chaque entrée entièrement dans le fichier. Une
/// icône tronquée est refusée, jamais affichée à moitié.
pub fn validate_ico(bytes: &[u8]) -> Result<usize, String> {
    if bytes.len() < 6 || bytes[0..2] != [0, 0] || bytes[2..4] != [1, 0] {
        return Err("en-tête ICO invalide".into());
    }
    let count = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    if count == 0 || count > 32 {
        return Err(format!("nombre d'images ICO invalide : {count}"));
    }
    let header_len = 6 + 16 * count;
    if bytes.len() < header_len {
        return Err("ICO tronqué dans son en-tête".into());
    }
    for i in 0..count {
        let entry = 6 + 16 * i;
        let size = u32::from_le_bytes(bytes[entry + 8..entry + 12].try_into().unwrap()) as usize;
        let offset =
            u32::from_le_bytes(bytes[entry + 12..entry + 16].try_into().unwrap()) as usize;
        if size == 0 || offset < header_len || offset.checked_add(size).is_none_or(|end| end > bytes.len()) {
            return Err(format!("entrée ICO {i} hors fichier"));
        }
    }
    Ok(count)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 (FIPS 180-4), sans dépendance.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1,
        0x923f82a4, 0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3,
        0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
        0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147,
        0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
        0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
        0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208,
        0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c,
        0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for block in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, value) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(value);
        }
    }
    let mut out = [0u8; 32];
    for (i, value) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&value.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entries() -> Vec<PayloadEntry> {
        let mut entries: Vec<PayloadEntry> = PAYLOAD_FILES
            .iter()
            .filter(|name| **name != "SHA256SUMS.txt")
            .map(|name| PayloadEntry {
                name: name.to_string(),
                data: if *name == "VERSION.txt" {
                    b"PandiaNeuf 0.1.0\n".to_vec()
                } else {
                    format!("contenu {name}").into_bytes()
                },
            })
            .collect();
        let sums = entries
            .iter()
            .map(|e| format!("{}  {}", hex(&sha256(&e.data)), e.name))
            .collect::<Vec<_>>()
            .join("\n");
        entries.push(PayloadEntry {
            name: "SHA256SUMS.txt".into(),
            data: sums.into_bytes(),
        });
        entries
    }

    #[test]
    fn sha256_vecteurs_officiels() {
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(&sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            hex(&sha256(&vec![b'a'; 1_000_000])),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn fenetre_setup_police_windows_variable() {
        // Ancienne directive : Segoe UI Variable partout,
        // installateur compris, jamais Segoe UI seule.
        let main = include_str!("main.rs");
        assert!(main.contains("wide(\"Segoe UI Variable\")"));
        assert!(!main.contains("wide(\"Segoe UI\")"));
    }

    #[test]
    fn pied_fenetre_lancer_seulement_apres_succes() {
        // Bug vu à l'écran le 23 décembre 2026 : « Lancer
        // Pandia » visible, même désactivé, avant
        // l'installation. Il n'apparaît qu'après un succès
        // d'installation/mise à jour/réinstallation vérifié.
        for phase in [
            SetupFooterPhase::Ready,
            SetupFooterPhase::Running,
            SetupFooterPhase::Failed,
        ] {
            for uninstall in [false, true] {
                let footer = setup_footer(phase, uninstall);
                assert!(!footer.launch_visible, "{phase:?} uninstall={uninstall}");
                assert!(footer.action_visible);
                assert!(footer.cancel_visible);
                // Annuler + action : voisins, bord droit commun.
                assert_eq!(footer.cancel_geometry, (224, 128));
                assert_eq!(footer.primary_geometry, (364, 220));
                assert_eq!(
                    footer.cancel_geometry.0 + footer.cancel_geometry.1 + 12,
                    footer.primary_geometry.0
                );
                assert_eq!(
                    footer.primary_geometry.0 + footer.primary_geometry.1,
                    584
                );
            }
        }
        // Succès d'installation : Fermer + Lancer, Installer
        // masqué, principal toujours à droite au même endroit.
        let footer = setup_footer(SetupFooterPhase::Succeeded, false);
        assert!(footer.launch_visible);
        assert!(!footer.action_visible);
        assert!(footer.cancel_visible);
        assert_eq!(footer.cancel_geometry, (224, 128));
        assert_eq!(footer.primary_geometry, (364, 220));
        // Succès de désinstallation : ni Lancer ni action,
        // Fermer seul en principal à droite, sans trou.
        let footer = setup_footer(SetupFooterPhase::Succeeded, true);
        assert!(!footer.launch_visible);
        assert!(!footer.action_visible);
        assert!(footer.cancel_visible);
        assert_eq!(footer.cancel_geometry, (364, 220));
        // La fenêtre masque réellement le bouton avant le
        // succès et garde une entrée Entrée par état.
        let main = include_str!("main.rs");
        for attendu in [
            "ShowWindow(launch, SW_HIDE)",
            "fn apply_footer",
            "setup_footer(phase, uninstall)",
            "(SetupFooterPhase::Succeeded, false) =>",
        ] {
            assert!(main.contains(attendu), "setup/src/main.rs sans {attendu}");
        }
    }

    #[test]
    fn charge_utile_aller_retour() {
        let file = append_payload(b"MZsouche", &sample_entries());
        let payload = decode_payload(&file).expect("charge utile valide");
        assert_eq!(payload.version, "0.1.0");
        assert_eq!(payload.entries.len(), PAYLOAD_FILES.len());
        assert_eq!(payload.get("libmpv-2.dll"), Some(&b"contenu libmpv-2.dll"[..]));
    }

    #[test]
    fn charge_utile_corrompue_refusee() {
        let mut file = append_payload(b"MZsouche", &sample_entries());
        let pos = file.len() - FOOTER_LEN - 5;
        file[pos] ^= 0xFF;
        assert!(decode_payload(&file).unwrap_err().contains("corrompu"));
        // Souche seule, sans charge utile.
        assert!(decode_payload(b"MZsouche").is_err());
        // Pied tronqué.
        let file = append_payload(b"MZsouche", &sample_entries());
        assert!(decode_payload(&file[..file.len() - 3]).is_err());
    }

    #[test]
    fn charge_utile_hors_liste_blanche_refusee() {
        let mut entries = sample_entries();
        entries[0].name = "..\\evil.exe".into();
        let file = append_payload(b"MZsouche", &entries);
        assert!(decode_payload(&file).unwrap_err().contains("liste blanche"));
    }

    #[test]
    fn empreinte_fichier_differente_refusee() {
        // Pied correct mais SHA256SUMS menteur : double garde.
        let mut entries = sample_entries();
        entries[1].data = b"autre contenu".to_vec();
        let file = append_payload(b"MZsouche", &entries);
        assert!(decode_payload(&file).unwrap_err().contains("empreinte différente"));
    }

    #[test]
    fn decisions_version() {
        assert_eq!(decide_action("0.2.0", None), SetupAction::Install);
        assert_eq!(
            decide_action("0.2.0", Some("app=PandiaNeuf\nversion=0.1.0\n")),
            SetupAction::Update { from: "0.1.0".into() }
        );
        assert_eq!(
            decide_action("0.1.0", Some("version=0.1.0\n")),
            SetupAction::Reinstall
        );
        assert_eq!(
            decide_action("0.1.0", Some("version=0.2.0\n")),
            SetupAction::RefuseDowngrade { from: "0.2.0".into() }
        );
        assert_eq!(
            decide_action("0.1.0", Some("version=???\n")),
            SetupAction::RefuseUnknown
        );
        assert_eq!(decide_action("0.1.0", Some("")), SetupAction::RefuseUnknown);
        // Préversion inférieure à la finale.
        assert_eq!(
            decide_action("0.1.0", Some("version=0.1.0-beta.1\n")),
            SetupAction::Update { from: "0.1.0-beta.1".into() }
        );
    }

    #[test]
    fn arguments_stricts() {
        let args = parse_args(["/S".into(), "/ASSOCIATIONS=1".into(), "/DESKTOP=0".into()])
            .unwrap();
        assert_eq!(args.mode, Mode::Silent);
        assert!(args.choices.associations);
        assert!(!args.choices.desktop_shortcut);
        assert!(args.choices.start_menu_shortcut);
        assert_eq!(parse_args([] as [String; 0]).unwrap(), Args::default());
        assert!(parse_args(["/INCONNU".into()]).is_err());
        assert!(parse_args(["/PURGE".into()]).is_err());
        assert!(parse_args(["/ASSOCIATIONS=peut-etre".into()]).is_err());
        let args = parse_args(["/LOG=C:\\Temp\\Pandia Setup.log".into()]).unwrap();
        assert_eq!(args.log_path.as_deref(), Some("C:\\Temp\\Pandia Setup.log"));
    }

    #[test]
    fn plans_scripts() {
        let plan = script_plan(
            &SetupAction::Install,
            false,
            false,
            Choices::default(),
            "C:\\Temp\\staging",
            "0.1.0",
            "D:\\Applications\\PandiaNeuf",
        )
        .unwrap();
        assert_eq!(plan.script_name, "install.ps1");
        assert!(plan
            .arguments
            .windows(2)
            .any(|pair| pair == ["-InstallDir", "D:\\Applications\\PandiaNeuf"]));
        // Défauts : ni associations forcées, ni Bureau, menu oui.
        assert!(!plan.arguments.iter().any(|a| a == "-RegisterAssociations"));
        assert!(plan.arguments.iter().any(|a| a == "-NoDesktopShortcut"));
        assert!(!plan.arguments.iter().any(|a| a == "-NoStartMenuShortcut"));

        let plan = script_plan(
            &SetupAction::Update { from: "0.1.0".into() },
            false,
            false,
            Choices::default(),
            "C:\\Temp\\staging",
            "0.2.0",
            "D:\\Applications\\PandiaNeuf",
        )
        .unwrap();
        assert_eq!(plan.script_name, "update.ps1");

        let plan = script_plan(
            &SetupAction::Install,
            true,
            true,
            Choices::default(),
            "C:\\Temp\\staging",
            "0.1.0",
            "D:\\Applications\\PandiaNeuf",
        )
        .unwrap();
        assert_eq!(plan.script_name, "uninstall.ps1");
        assert!(plan.arguments.iter().any(|a| a == "-PurgeData"));

        assert!(script_plan(
            &SetupAction::RefuseDowngrade { from: "9.9.9".into() },
            false,
            false,
            Choices::default(),
            "C:\\Temp\\staging",
            "0.1.0",
            "D:\\Applications\\PandiaNeuf",
        )
        .is_none());
    }

    #[test]
    fn base64_icone() {
        assert_eq!(decode_base64("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(decode_base64("aGVs\nbG8=").unwrap(), b"hello");
        assert!(decode_base64("aGVsbG8").is_err());
        assert!(decode_base64("aGV#").is_err());
    }

    #[test]
    fn base64_commentaires_et_vrai_fichier() {
        assert_eq!(
            decode_base64("# commentaire\n# autre\naGVsbG8=\n").unwrap(),
            b"hello"
        );
        assert!(decode_base64("aGVs#bG8=").is_err());
        // Le vrai fichier versionné, commentaires compris,
        // décode en ICO complet et valide.
        let encoded = include_str!("../../packaging/panda.ico.b64.txt");
        let ico = decode_base64(encoded).expect("vrai panda.ico.b64.txt");
        assert_eq!(validate_ico(&ico).unwrap(), 7);
        // Entrée tronquée refusée.
        let mut truncated = ico.clone();
        truncated.truncate(ico.len() - 10);
        assert!(validate_ico(&truncated).is_err());
    }

    #[test]
    fn icone_staging_hors_paquet() {
        // Le nom staging ne doit jamais être panda.ico (piège
        // SHA256SUMS d'install.ps1) ni un fichier du paquet.
        assert_eq!(SETUP_ICON_NAME, "panda-setup.ico");
        assert!(!PAYLOAD_FILES.contains(&SETUP_ICON_NAME));
        let main = include_str!("main.rs");
        assert!(main.contains("SETUP_ICON_NAME"));
        assert!(!main.contains("join(\"panda.ico\")"));
    }

    #[test]
    fn arguments_modes_stricts() {
        for bad in [
            vec!["/S=0"],
            vec!["/S=1"],
            vec!["/VERIFY=0"],
            vec!["/S", "/VERIFY"],
            vec!["/VERIFY", "/S"],
            vec!["/S", "/S"],
            vec!["/VERIFY", "/DESKTOP=1"],
            vec!["/LOG=a.log", "/LOG=b.log"],
        ] {
            let args: Vec<String> = bad.iter().map(|s| s.to_string()).collect();
            assert!(parse_args(args).is_err(), "{bad:?} doit être refusé");
        }
    }

    #[test]
    fn manifeste_absent_illisible_partiel() {
        assert_eq!(
            decide_action_state("0.2.0", &ManifestState::Absent, false),
            SetupAction::Install
        );
        assert_eq!(
            decide_action_state("0.2.0", &ManifestState::Absent, true),
            SetupAction::RefuseUnknown
        );
        assert_eq!(
            decide_action_state("0.2.0", &ManifestState::Unreadable, false),
            SetupAction::RefuseUnknown
        );
    }

    #[test]
    fn versions_preversion_strictes() {
        assert!(Version::parse("0.1.0-beta.1").is_some());
        assert!(Version::parse("0.1.0-beta.01").is_none());
        assert!(Version::parse("01.0.0").is_none());
        assert!(Version::parse("0.1.0+build..1").is_none());
        assert!(versions_exactly_equal("0.1.0-beta.1", "0.1.0-beta.1"));
        assert!(!versions_exactly_equal("0.1.0-beta.1", "0.1.0"));
        assert!(!versions_exactly_equal("0.1.0+build1", "0.1.0"));
    }

    #[test]
    fn choix_ignores_refuses() {
        let explicit = parse_args(["/S".into(), "/DESKTOP=1".into()]).unwrap();
        assert!(validate_choices(
            &SetupAction::Update { from: "0.1.0".into() },
            &explicit
        )
        .is_err());
        assert!(validate_choices(&SetupAction::Install, &explicit).is_ok());
        let plain = parse_args(["/S".into()]).unwrap();
        assert!(validate_choices(
            &SetupAction::Update { from: "0.1.0".into() },
            &plain
        )
        .is_ok());
        let uninstall =
            parse_args(["/S".into(), "/UNINSTALL".into(), "/DESKTOP=1".into()]).unwrap();
        assert!(validate_choices(&SetupAction::Install, &uninstall).is_err());
    }


    #[test]
    fn dossier_installation_choisi_normalise() {
        assert_eq!(
            normalize_install_dir(r"D:\Applications").unwrap(),
            r"D:\Applications\PandiaNeuf"
        );
        assert_eq!(
            normalize_install_dir("d:/Applications/PandiaNeuf/").unwrap(),
            r"D:\Applications\PandiaNeuf"
        );
        assert_eq!(
            normalize_install_dir(r"C:\Users\Léa\Apps").unwrap(),
            r"C:\Users\Léa\Apps\PandiaNeuf"
        );
        for bad in [
            "",
            r"Applications\Pandia",
            r"C:Applications",
            r"\\serveur\partage\Apps",
            r"C:\Windows\PandiaNeuf",
            r"C:\Program Files\PandiaNeuf",
            r"D:\Apps\..\PandiaNeuf",
            r"D:\Apps\CON",
            r"D:\Apps\Nom?",
        ] {
            assert!(normalize_install_dir(bad).is_err(), "{bad} refusé");
        }
        assert!(same_install_dir(
            r"d:\applications\pandianeuf\\",
            r"D:\Applications\PandiaNeuf"
        ));
        assert!(!same_install_dir(
            r"D:\Applications\PandiaNeuf2",
            r"D:\Applications\PandiaNeuf"
        ));
        let args = parse_args([
            "/S".into(),
            r"/DIR=D:\Applications".into(),
        ])
        .unwrap();
        assert_eq!(args.install_dir.as_deref(), Some(r"D:\Applications"));
        assert!(parse_args([
            "/S".into(),
            r"/DIR=D:\Applications".into(),
            r"/INSTALLDIR=E:\Apps".into(),
        ])
        .is_err());
        assert!(parse_args([
            "/VERIFY".into(),
            r"/DIR=D:\Applications".into(),
        ])
        .is_err());
    }

    #[test]
    fn staging_reel_icone_et_nettoyage() {
        // Staging réel : vraie icône versionnée (commentaires
        // compris) extraite sous panda-setup.ico, jamais
        // panda.ico, puis nettoyage complet du dossier.
        let mut entries = sample_entries();
        for entry in entries.iter_mut() {
            if entry.name == "panda.ico.b64.txt" {
                entry.data =
                    include_bytes!("../../packaging/panda.ico.b64.txt").to_vec();
            }
        }
        // Sommes recalculées comme le ferait package.ps1.
        let sums = entries
            .iter()
            .filter(|e| e.name != "SHA256SUMS.txt")
            .map(|e| format!("{}  {}", hex(&sha256(&e.data)), e.name))
            .collect::<Vec<_>>()
            .join("\n");
        for entry in entries.iter_mut() {
            if entry.name == "SHA256SUMS.txt" {
                entry.data = sums.clone().into_bytes();
            }
        }
        let payload = Payload {
            version: "0.1.0".into(),
            entries,
        };
        let root = std::env::temp_dir().join(format!(
            "PandiaSetupTest-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let staging = extract_staging(&payload, &root).expect("staging réel");
        assert!(staging.join(SETUP_ICON_NAME).is_file());
        assert!(!staging.join("panda.ico").exists());
        let ico = std::fs::read(staging.join(SETUP_ICON_NAME)).unwrap();
        assert_eq!(validate_ico(&ico).unwrap(), 7);
        for name in PAYLOAD_FILES {
            assert!(staging.join(name).is_file(), "{name} extrait");
        }
        cleanup_staging(&staging, &payload).expect("nettoyage complet");
        assert!(!staging.exists());
        // Icône corrompue : extraction refusée, aucun staging
        // partiel abandonné sous la racine de test.
        let mut bad = payload.clone();
        for entry in bad.entries.iter_mut() {
            if entry.name == "panda.ico.b64.txt" {
                entry.data = b"# commentaire\n####".to_vec();
            }
        }
        assert!(extract_staging(&bad, &root).is_err());
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        std::fs::remove_dir(&root).unwrap();
    }
}
