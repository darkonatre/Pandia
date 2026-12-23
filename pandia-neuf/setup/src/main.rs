//! Souche de l'installateur unique Pandia.
//!
//! Double-clic : fenêtre panda sur bandeau monochrome IINA, choix
//! explicites (associations jamais forcées), installation par
//! utilisateur sans droit administrateur et sans fenêtre
//! PowerShell visible. La charge utile annexée est vérifiée
//! par empreinte avant toute extraction ; l'installation, la
//! mise à niveau (sauvegarde + rollback) et la désinstallation
//! réutilisent les scripts éprouvés du paquet, lancés cachés.
//! Aucun processus n'est arrêté : si Pandia tourne, le script
//! refuse proprement et l'écran le dit.
//!
//! Modes : `/S` silencieux (choix par arguments), `/VERIFY`
//! vérification seule, `/UNINSTALL` (+`/PURGE`), `/LOG=<chemin>`,
//! `/ASSOCIATIONS=0|1`, `/DESKTOP=0|1`, `/STARTMENU=0|1`.
//! `/S` et `/VERIFY` ne prennent aucune valeur (`/S=0` refusé)
//! et ne se combinent pas.
//! Codes de sortie : 0 ok, 1 annulé par l'utilisateur (fenêtre
//! fermée sans rien lancer, distinct d'un succès), 2 charge
//! utile corrompue/absente, 3 refus (version, manifeste
//! illisible, choix non honorables, rien à désinstaller),
//! 4 échec du script (délai dépassé compris), 5 arguments,
//! 6 plateforme non Windows, 7 journal ou nettoyage temporaire
//! en échec, 8 opération partielle (script terminé mais état
//! final non conforme : restes après désinstallation ou
//! installation incomplète).

#![cfg_attr(windows, windows_subsystem = "windows")]

use pandia_setup::{decode_payload, parse_args, versions_exactly_equal, Args, Mode};
#[cfg(windows)]
use pandia_setup::{
    decide_action_state, parse_manifest_version, script_plan, sha256,
    cleanup_staging, extract_staging, validate_choices, Choices, ManifestState, Payload,
    SetupAction, SETUP_ICON_NAME,
};
use std::io::Write;
use std::path::PathBuf;
#[cfg(windows)]
use std::path::Path;
use std::process::ExitCode;

const EXIT_OK: u8 = 0;
#[cfg(windows)]
const EXIT_CANCELLED: u8 = 1;
const EXIT_PAYLOAD: u8 = 2;
#[cfg(windows)]
const EXIT_REFUSED: u8 = 3;
#[cfg(windows)]
const EXIT_SCRIPT: u8 = 4;
const EXIT_USAGE: u8 = 5;
const EXIT_LOG: u8 = 7;
#[cfg(windows)]
const EXIT_PARTIAL: u8 = 8;
#[cfg(not(windows))]
const EXIT_PLATFORM: u8 = 6;

/// Journal : un `/LOG` impossible à ouvrir ou à écrire est
/// une erreur franche, jamais avalée. Ouverture vérifiée avant
/// toute extraction ; première erreur d'écriture mémorisée et
/// transformée en code de sortie 7 si tout le reste réussit.
struct Logger {
    path: Option<PathBuf>,
    first_error: std::sync::Mutex<Option<String>>,
}

impl Logger {
    fn new(path: Option<PathBuf>) -> Result<Logger, String> {
        if let Some(path) = &path {
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .map_err(|e| format!("journal {} impossible à ouvrir : {e}", path.display()))?;
        }
        Ok(Logger {
            path,
            first_error: std::sync::Mutex::new(None),
        })
    }

    fn line(&self, text: &str) {
        eprintln!("{text}");
        if let Some(path) = &self.path {
            let result = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .and_then(|mut file| writeln!(file, "{text}"));
            if let Err(error) = result {
                let mut guard = self.first_error.lock().unwrap_or_else(|e| e.into_inner());
                if guard.is_none() {
                    *guard = Some(format!(
                        "écriture du journal {} impossible : {error}",
                        path.display()
                    ));
                }
            }
        }
    }

    fn failure(&self) -> Option<String> {
        self.first_error.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let args = match parse_args(raw_args) {
        Ok(args) => args,
        Err(error) => {
            eprintln!("Pandia Setup : {error}");
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let logger = match Logger::new(args.log_path.as_ref().map(PathBuf::from)) {
        Ok(logger) => logger,
        Err(error) => {
            eprintln!("Pandia Setup : {error}. Rien n'a été modifié.");
            return ExitCode::from(EXIT_LOG);
        }
    };
    let code = run(&args, &logger);
    // Un journal demandé mais non écrit ne doit pas passer
    // pour un succès complet.
    if code == EXIT_OK {
        if let Some(error) = logger.failure() {
            eprintln!("Pandia Setup : {error}");
            return ExitCode::from(EXIT_LOG);
        }
    }
    ExitCode::from(code)
}

fn run(args: &Args, logger: &Logger) -> u8 {
    let exe_path = match std::env::current_exe() {
        Ok(path) => path,
        Err(error) => {
            logger.line(&format!("Chemin de l'installateur illisible : {error}"));
            return EXIT_PAYLOAD;
        }
    };
    let bytes = match std::fs::read(&exe_path) {
        Ok(bytes) => bytes,
        Err(error) => {
            logger.line(&format!("Lecture de l'installateur impossible : {error}"));
            return EXIT_PAYLOAD;
        }
    };
    // Intégrité vérifiée en mémoire, avant toute extraction et
    // avant toute modification : corrompu = refus propre.
    let payload = match decode_payload(&bytes) {
        Ok(payload) => payload,
        Err(error) => {
            logger.line(&format!("Installateur refusé : {error}. Rien n'a été modifié."));
            show_error(args, &format!("{error}.\n\nRien n'a été modifié."));
            return EXIT_PAYLOAD;
        }
    };
    // La souche et la charge utile doivent être de la même
    // version (package.ps1 le garantit, on revérifie ici).
    let stub_version = env!("CARGO_PKG_VERSION");
    // Égalité exacte, préversion comprise : une souche
    // 0.1.0-beta.1 ne doit pas porter une charge 0.1.0.
    if !versions_exactly_equal(stub_version, &payload.version) {
        let message = format!(
            "Version de la souche ({stub_version}) différente de la charge utile ({})",
            payload.version
        );
        logger.line(&format!("Installateur refusé : {message}. Rien n'a été modifié."));
        show_error(args, &format!("{message}.\n\nRien n'a été modifié."));
        return EXIT_PAYLOAD;
    }
    logger.line(&format!(
        "Charge utile Pandia {} vérifiée ({} fichiers, empreintes concordantes).",
        payload.version,
        payload.entries.len()
    ));
    if args.mode == Mode::VerifyOnly {
        logger.line("Vérification seule : rien extrait, rien modifié.");
        return EXIT_OK;
    }
    #[cfg(not(windows))]
    {
        let _ = &payload;
        logger.line("L'installation Pandia est Windows uniquement ; vérification réussie.");
        return EXIT_PLATFORM;
    }
    #[cfg(windows)]
    {
        windows_run(args, logger, &payload)
    }
}

#[cfg(not(windows))]
fn show_error(_args: &Args, _message: &str) {}

/// Dossier d'installation par utilisateur, même identité que
/// `install.ps1` : `%LOCALAPPDATA%\Programs\PandiaNeuf`.
#[cfg(windows)]
fn install_dir() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(local).join("Programs").join("PandiaNeuf"))
}

/// Délai maximal d'un script d'installation : copier ~140 Mo
/// sur un disque lent reste très en dessous ; au-delà, l'arbre
/// de processus est terminé et l'échec est dit, jamais un
/// installateur pendu pour toujours.
#[cfg(windows)]
const SCRIPT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15 * 60);
/// Sortie capturée bornée par flux : au-delà on continue de
/// vider le tuyau (pas de blocage) sans garder davantage.
#[cfg(windows)]
const MAX_CAPTURE: usize = 1024 * 1024;

#[cfg(windows)]
fn spawn_reader(
    mut pipe: impl std::io::Read + Send + 'static,
) -> std::sync::mpsc::Receiver<(Vec<u8>, bool)> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut kept = Vec::new();
        let mut truncated = false;
        let mut buffer = [0u8; 8192];
        loop {
            match pipe.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    if kept.len() < MAX_CAPTURE {
                        let take = read.min(MAX_CAPTURE - kept.len());
                        kept.extend_from_slice(&buffer[..take]);
                        truncated |= take < read;
                    } else {
                        truncated = true;
                    }
                }
            }
        }
        let _ = sender.send((kept, truncated));
    });
    receiver
}

/// Attente bornée d'un lecteur de tuyau : un processus
/// détaché gardant le tuyau ouvert ne doit jamais pendre
/// l'installateur après la fin (ou l'arrêt) du script.
#[cfg(windows)]
fn collect_reader(
    reader: Option<std::sync::mpsc::Receiver<(Vec<u8>, bool)>>,
) -> (Vec<u8>, bool) {
    match reader {
        Some(receiver) => receiver
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap_or_else(|_| (Vec::new(), true)),
        None => (Vec::new(), false),
    }
}

/// Termine tout l'arbre du script (PowerShell et ses enfants)
/// via le `taskkill` système, puis le processus direct en
/// repli. Borné : on n'attend pas indéfiniment le nettoyage.
#[cfg(windows)]
fn terminate_tree(child: &mut std::process::Child, logger: &Logger) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let pid = child.id();
    let taskkill = std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join("System32").join("taskkill.exe"))
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("taskkill.exe"));
    match std::process::Command::new(&taskkill)
        .args(["/PID", &pid.to_string(), "/T", "/F"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
    {
        Ok(mut killer) => {
            let deadline =
                std::time::Instant::now() + std::time::Duration::from_secs(10);
            loop {
                match killer.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) if std::time::Instant::now() < deadline => {
                        std::thread::sleep(std::time::Duration::from_millis(50));
                    }
                    _ => {
                        let _ = killer.kill();
                        let _ = killer.wait();
                        break;
                    }
                }
            }
        }
        Err(error) => {
            logger.line(&format!("taskkill impossible ({error}) : arrêt direct."));
        }
    }
    let _ = child.kill();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        match child.try_wait() {
            Ok(Some(_)) | Err(_) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Ok(None) => {
                logger.line("Processus du script toujours présent après arrêt forcé.");
                break;
            }
        }
    }
}

/// Lance le script embarqué via PowerShell système, fenêtre
/// cachée, sortie capturée dans le journal, délai maximal et
/// groupe de processus propre. Aucun droit administrateur
/// demandé, aucun processus étranger arrêté.
#[cfg(windows)]
fn run_script(
    staging: &Path,
    expected: &[(String, [u8; 32])],
    action: &SetupAction,
    args: &Args,
    choices: Choices,
    version: &str,
    logger: &Logger,
) -> Result<String, String> {
    // Relecture disque avant execution : ce qui va tourner est
    // exactement ce qui a ete verifie en memoire, meme si le
    // dossier temporaire a ete touche entre extraction et
    // lancement.
    for (name, hash) in expected {
        let on_disk = std::fs::read(staging.join(name))
            .map_err(|e| format!("relecture de {name} impossible : {e}"))?;
        if sha256(&on_disk) != *hash {
            return Err(format!(
                "{name} a change apres extraction : execution refusee, rien lance"
            ));
        }
    }
    let plan = script_plan(
        action,
        args.uninstall,
        args.purge_data,
        choices,
        &staging.to_string_lossy(),
        version,
    )
    .ok_or("action refusée")?;
    let powershell = std::env::var_os("SystemRoot")
        .map(|root| {
            PathBuf::from(root)
                .join("System32")
                .join("WindowsPowerShell")
                .join("v1.0")
                .join("powershell.exe")
        })
        .filter(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("powershell.exe"));
    let script_path = staging.join(plan.script_name);
    logger.line(&format!(
        "Exécution cachée de {} {}",
        plan.script_name,
        plan.arguments.join(" ")
    ));
    let mut command = std::process::Command::new(&powershell);
    command
        .arg("-NoProfile")
        .arg("-NonInteractive")
        .arg("-ExecutionPolicy")
        .arg("Bypass")
        .arg("-WindowStyle")
        .arg("Hidden")
        .arg("-File")
        .arg(&script_path)
        .args(&plan.arguments)
        .env("PANDIA_UPDATE_LANG", "fr")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        command.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("lancement de PowerShell impossible : {e}"))?;
    let stdout_reader = child.stdout.take().map(spawn_reader);
    let stderr_reader = child.stderr.take().map(spawn_reader);
    let deadline = std::time::Instant::now() + SCRIPT_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if std::time::Instant::now() >= deadline {
                    logger.line(&format!(
                        "Délai de {} minutes dépassé pour {} : arrêt de l'arbre de processus.",
                        SCRIPT_TIMEOUT.as_secs() / 60,
                        plan.script_name
                    ));
                    terminate_tree(&mut child, logger);
                    // Vider les lecteurs sans les attendre
                    // indéfiniment : l'arbre est terminé, les
                    // tuyaux se ferment.
                    let _ = collect_reader(stdout_reader);
                    let _ = collect_reader(stderr_reader);
                    return Err(format!(
                        "{} a dépassé le délai de {} minutes et a été arrêté ; état à vérifier avant de réessayer",
                        plan.script_name,
                        SCRIPT_TIMEOUT.as_secs() / 60
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(error) => {
                terminate_tree(&mut child, logger);
                return Err(format!("attente de PowerShell impossible : {error}"));
            }
        }
    };
    let (stdout_bytes, stdout_truncated) = collect_reader(stdout_reader);
    let (stderr_bytes, stderr_truncated) = collect_reader(stderr_reader);
    let stdout = String::from_utf8_lossy(&stdout_bytes).to_string();
    let stderr = String::from_utf8_lossy(&stderr_bytes).to_string();
    for line in stdout.lines().chain(stderr.lines()) {
        logger.line(line);
    }
    if stdout_truncated || stderr_truncated {
        logger.line("Sortie du script tronquée dans le journal (borne de capture).");
    }
    if status.success() {
        // Les deux flux : l'appelant y cherche les
        // avertissements de désinstallation partielle.
        Ok(format!("{stdout}\n{stderr}"))
    } else {
        Err(format!(
            "{} a échoué (code {}). {}",
            plan.script_name,
            status.code().unwrap_or(-1),
            last_meaningful_line(&stderr).unwrap_or_else(|| {
                last_meaningful_line(&stdout).unwrap_or_default()
            })
        ))
    }
}

#[cfg(windows)]
fn last_meaningful_line(text: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .last()
        .map(|line| line.chars().take(300).collect())
}

/// État du manifeste existant : absent, présent, ou présent
/// mais illisible. Seul `NotFound` vaut absence ; permission,
/// UTF-8 cassé ou dossier à la place du fichier = illisible.
#[cfg(windows)]
fn read_manifest(install: &Path) -> ManifestState {
    match std::fs::read_to_string(install.join("install-manifest.txt")) {
        Ok(text) => ManifestState::Present(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            ManifestState::Absent
        }
        Err(_) => ManifestState::Unreadable,
    }
}

#[cfg(windows)]
fn dir_nonempty(dir: &Path) -> bool {
    std::fs::read_dir(dir)
        .map(|mut entries| entries.next().is_some())
        .unwrap_or(false)
}

#[cfg(windows)]
fn remaining_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .flatten()
                .take(9)
                .map(|entry| entry.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    if names.len() > 8 {
        names.truncate(8);
        names.push("…".to_string());
    }
    names
}

/// Vérification de l'état final après un script terminé en
/// succès : un code 0 ne suffit pas. Installation/mise à
/// niveau : manifeste à la version exacte du paquet,
/// exécutable et libmpv présents et non vides.
/// Désinstallation : dossier d'installation absent ou vide
/// (et données retirées si purge demandée), sinon partielle
/// dite comme telle avec les restes, jamais « proprement ».
#[cfg(windows)]
fn verify_outcome(
    install: &Path,
    args: &Args,
    version: &str,
) -> Result<(), String> {
    if args.uninstall {
        if dir_nonempty(install) {
            return Err(format!(
                "désinstallation partielle : il reste {} dans {} (fichiers inconnus ou verrouillés, laissés intacts)",
                remaining_names(install).join(", "),
                install.display()
            ));
        }
        if args.purge_data {
            if let Some(appdata) = std::env::var_os("APPDATA") {
                let data = PathBuf::from(appdata).join("PandiaNeuf");
                if dir_nonempty(&data) {
                    return Err(format!(
                        "purge partielle : il reste {} dans {}",
                        remaining_names(&data).join(", "),
                        data.display()
                    ));
                }
            }
        }
        return Ok(());
    }
    let installed = match read_manifest(install) {
        ManifestState::Present(text) => parse_manifest_version(&text),
        _ => None,
    };
    if installed.as_deref() != Some(version) {
        return Err(format!(
            "installation partielle : manifeste à la version {} au lieu de {version}",
            installed.as_deref().unwrap_or("illisible")
        ));
    }
    for name in ["PandiaNeuf.exe", "libmpv-2.dll"] {
        let ok = std::fs::metadata(install.join(name))
            .map(|meta| meta.is_file() && meta.len() > 0)
            .unwrap_or(false);
        if !ok {
            return Err(format!(
                "installation partielle : {name} absent ou vide dans {}",
                install.display()
            ));
        }
    }
    Ok(())
}

/// Script + vérification d'état final, code de sortie porté
/// avec l'erreur : 4 échec du script, 8 partiel.
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn run_and_verify(
    staging: &Path,
    expected: &[(String, [u8; 32])],
    action: &SetupAction,
    args: &Args,
    choices: Choices,
    version: &str,
    install: &Path,
    logger: &Logger,
) -> Result<(), (u8, String)> {
    let output = run_script(staging, expected, action, args, choices, version, logger)
        .map_err(|error| (EXIT_SCRIPT, error))?;
    verify_outcome(install, args, version).map_err(|error| (EXIT_PARTIAL, error))?;
    // Désinstallation : tout avertissement du script signifie
    // un reste conservé (raccourci, clé, dossier) même si le
    // dossier d'installation est vide. Partiel dit, jamais
    // « proprement » par-dessus un reste.
    if args.uninstall {
        if let Some(warning) = output
            .lines()
            .map(str::trim)
            .find(|line| line.starts_with("WARNING:"))
        {
            return Err((
                EXIT_PARTIAL,
                format!(
                    "désinstallation partielle : {}",
                    warning.chars().take(300).collect::<String>()
                ),
            ));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn windows_run(args: &Args, logger: &Logger, payload: &Payload) -> u8 {
    let Some(install) = install_dir() else {
        logger.line("LOCALAPPDATA introuvable : installation impossible.");
        show_error(args, "Dossier utilisateur introuvable. Rien n'a été modifié.");
        return EXIT_SCRIPT;
    };
    let manifest = read_manifest(&install);
    let installed_version = match &manifest {
        ManifestState::Present(text) => parse_manifest_version(text),
        _ => None,
    };
    let action = decide_action_state(
        &payload.version,
        &manifest,
        dir_nonempty(&install),
    );
    if args.uninstall {
        // Rien à désinstaller : ni dossier ni manifeste, et
        // pas de purge de données demandée. Refus distinct
        // plutôt qu'un faux succès.
        let nothing = matches!(manifest, ManifestState::Absent)
            && !dir_nonempty(&install)
            && !args.purge_data;
        if nothing {
            let message = "Pandia n'est pas installé pour ce compte : rien à désinstaller.";
            logger.line(message);
            show_error(args, message);
            return EXIT_REFUSED;
        }
        // Manifeste illisible ou installation partielle : la
        // désinstallation reste permise, elle nettoie les
        // fichiers connus et l'état final est vérifié.
    } else {
        match &action {
            SetupAction::RefuseDowngrade { from } => {
                let message = format!(
                    "Pandia {from} est déjà installé, plus récent que ce paquet ({}). \
                     Retour en arrière refusé, rien n'a été modifié.",
                    payload.version
                );
                logger.line(&message);
                show_error(args, &message);
                return EXIT_REFUSED;
            }
            SetupAction::RefuseUnknown => {
                let message = "Une installation Pandia existe mais sa version est \
                               illisible ou partielle. Désinstalle-la d'abord depuis les réglages \
                               Windows. Rien n'a été modifié."
                    .to_string();
                logger.line(&message);
                show_error(args, &message);
                return EXIT_REFUSED;
            }
            _ => {}
        }
    }
    // Choix explicites non honorables (mise à niveau,
    // désinstallation) : refus avant extraction.
    if let Err(error) = validate_choices(&action, args) {
        logger.line(&format!("Refus : {error}. Rien n'a été modifié."));
        show_error(args, &format!("{error}.\n\nRien n'a été modifié."));
        return EXIT_REFUSED;
    }
    let staging = match extract_staging(payload, &std::env::temp_dir()) {
        Ok(staging) => staging,
        Err(error) => {
            logger.line(&format!("Extraction refusée : {error}"));
            show_error(args, &format!("{error}.\n\nRien n'a été modifié."));
            return EXIT_SCRIPT;
        }
    };
    logger.line(&format!("Charge utile extraite dans {}.", staging.display()));
    let code = if args.mode == Mode::Silent {
        let expected: Vec<(String, [u8; 32])> = payload
            .entries
            .iter()
            .map(|e| (e.name.clone(), sha256(&e.data)))
            .collect();
        match run_and_verify(
            &staging,
            &expected,
            &action,
            args,
            args.choices,
            &payload.version,
            &install,
            logger,
        ) {
            Ok(()) => {
                logger.line(if args.uninstall {
                    "Désinstallation terminée et vérifiée."
                } else {
                    "Installation terminée et vérifiée."
                });
                EXIT_OK
            }
            Err((code, error)) => {
                logger.line(&format!("Échec : {error}"));
                code
            }
        }
    } else {
        gui::run(
            args,
            logger,
            payload,
            &staging,
            &install,
            &action,
            installed_version.as_deref(),
        )
    };
    match cleanup_staging(&staging, payload) {
        Ok(()) => code,
        Err(error) => {
            logger.line(&error);
            if code == EXIT_OK {
                EXIT_LOG
            } else {
                code
            }
        }
    }
}

#[cfg(windows)]
fn show_error(args: &Args, message: &str) {
    if args.mode == Mode::Gui {
        gui::message_box("Pandia", message, true);
    }
}

#[cfg(windows)]
mod gui {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::Mutex;

    type Hwnd = *mut std::ffi::c_void;
    type Hinstance = *mut std::ffi::c_void;
    type Lresult = isize;
    type Wparam = usize;
    type Lparam = isize;
    type Handle = usize;

    const WM_DESTROY: u32 = 0x0002;
    const WM_PAINT: u32 = 0x000F;
    const WM_CLOSE: u32 = 0x0010;
    const WM_SETTINGCHANGE: u32 = 0x001A;
    const WM_SYSCOLORCHANGE: u32 = 0x0015;
    const WM_SETFONT: u32 = 0x0030;
    const WM_SETICON: u32 = 0x0080;
    const WM_COMMAND: u32 = 0x0111;
    const WM_TIMER: u32 = 0x0113;
    const WM_CTLCOLORBTN: u32 = 0x0135;
    const WM_CTLCOLORSTATIC: u32 = 0x0138;
    const WM_DPICHANGED: u32 = 0x02E0;
    const WM_APP_DONE: u32 = 0x8000 + 1;

    const WS_OVERLAPPED: u32 = 0x0000_0000;
    const WS_CAPTION: u32 = 0x00C0_0000;
    const WS_SYSMENU: u32 = 0x0008_0000;
    const WS_MINIMIZEBOX: u32 = 0x0002_0000;
    const WS_CHILD: u32 = 0x4000_0000;
    const WS_VISIBLE: u32 = 0x1000_0000;
    const WS_TABSTOP: u32 = 0x0001_0000;
    const SS_ICON: u32 = 0x0000_0003;
    const SS_CENTERIMAGE: u32 = 0x0000_0200;
    const BS_AUTOCHECKBOX: u32 = 0x0000_0003;
    const BS_DEFPUSHBUTTON: u32 = 0x0000_0001;
    const BM_GETCHECK: u32 = 0x00F0;
    const BM_SETCHECK: u32 = 0x00F1;
    const BST_CHECKED: usize = 1;
    const SW_SHOW: i32 = 5;
    const IMAGE_ICON: u32 = 1;
    const LR_LOADFROMFILE: u32 = 0x0000_0010;
    const STM_SETICON: u32 = 0x0170;
    const IDC_ARROW: usize = 32512;
    const COLOR_WINDOW: i32 = 5;
    const COLOR_WINDOWTEXT: i32 = 8;
    const COLOR_BTNFACE: i32 = 15;
    const COLOR_BTNTEXT: i32 = 18;
    const TRANSPARENT: i32 = 1;
    const SPI_GETHIGHCONTRAST: u32 = 0x0042;
    const HCF_HIGHCONTRASTON: u32 = 0x0000_0001;
    const LOGPIXELSX: i32 = 88;
    /// Accent monochrome #f2f2f2 en COLORREF (0x00BBGGRR).
    const ACCENT: u32 = 0x00F2_F2F2;
    const WHITE: u32 = 0x00FF_FFFF;
    const DARK: u32 = 0x0022_2222;

    const IDOK: usize = 1;
    const IDCANCEL: usize = 2;
    const ID_TITLE: usize = 100;
    const ID_SUBTITLE: usize = 101;
    const ID_ICON: usize = 102;
    const ID_INFO: usize = 103;
    const ID_STATUS: usize = 104;
    const ID_ASSOC: usize = 201;
    const ID_DESKTOP: usize = 202;
    const ID_STARTMENU: usize = 203;
    const ID_PURGE: usize = 204;
    const ID_ACTION: usize = 301;
    const ID_CANCEL: usize = 302;
    const ID_LAUNCH: usize = 303;

    /// Géométrie de référence à 96 dpi : (id, x, y, largeur,
    /// hauteur, police 0 titre / 1 normale / 2 petite / -1).
    /// Tout est mis à l'échelle du dpi réel de la fenêtre.
    const LAYOUT: &[(usize, i32, i32, i32, i32, i32)] = &[
        (ID_ICON, 32, 24, 104, 104, -1),
        (ID_TITLE, 156, 30, 340, 52, 0),
        (ID_SUBTITLE, 158, 88, 350, 24, 1),
        (ID_INFO, 32, 164, 476, 62, 2),
        (ID_ASSOC, 32, 232, 476, 24, 1),
        (ID_DESKTOP, 32, 264, 300, 24, 1),
        (ID_STARTMENU, 32, 296, 340, 24, 1),
        (ID_PURGE, 32, 236, 460, 24, 1),
        (ID_STATUS, 32, 344, 476, 44, 2),
        (ID_LAUNCH, 32, 404, 176, 38, 1),
        (ID_CANCEL, 220, 404, 100, 38, 1),
        (ID_ACTION, 332, 404, 176, 38, 1),
    ];
    const CLIENT_W: i32 = 540;
    const CLIENT_H: i32 = 500;
    const HEADER_H: i32 = 152;

    #[repr(C)]
    struct WndClassW {
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(Hwnd, u32, Wparam, Lparam) -> Lresult>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: Hinstance,
        h_icon: *mut std::ffi::c_void,
        h_cursor: *mut std::ffi::c_void,
        hbr_background: *mut std::ffi::c_void,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: u32,
        w_param: Wparam,
        l_param: Lparam,
        time: u32,
        pt_x: i32,
        pt_y: i32,
    }

    #[repr(C)]
    struct PaintStruct {
        hdc: *mut std::ffi::c_void,
        f_erase: i32,
        rc_paint: Rect,
        f_restore: i32,
        f_inc_update: i32,
        rgb_reserved: [u8; 32],
    }

    #[repr(C)]
    struct HighContrastW {
        cb_size: u32,
        dw_flags: u32,
        // Ne jamais libérer ce pointeur : il appartient au
        // système (leçon du plantage LocalFree du lecteur).
        lpsz_default_scheme: *mut u16,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(class: *const WndClassW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: Hwnd,
            menu: *mut std::ffi::c_void,
            instance: Hinstance,
            param: *mut std::ffi::c_void,
        ) -> Hwnd;
        fn DefWindowProcW(hwnd: Hwnd, msg: u32, w: Wparam, l: Lparam) -> Lresult;
        fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
        fn UpdateWindow(hwnd: Hwnd) -> i32;
        fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
        fn IsDialogMessageW(hwnd: Hwnd, msg: *mut Msg) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> Lresult;
        fn PostQuitMessage(code: i32);
        fn DestroyWindow(hwnd: Hwnd) -> i32;
        fn SendMessageW(hwnd: Hwnd, msg: u32, w: Wparam, l: Lparam) -> Lresult;
        fn PostMessageW(hwnd: Hwnd, msg: u32, w: Wparam, l: Lparam) -> i32;
        fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> i32;
        fn EnableWindow(hwnd: Hwnd, enable: i32) -> i32;
        fn IsWindowEnabled(hwnd: Hwnd) -> i32;
        fn GetDlgItem(hwnd: Hwnd, id: i32) -> Hwnd;
        fn SetFocus(hwnd: Hwnd) -> Hwnd;
        fn LoadCursorW(instance: Hinstance, name: usize) -> *mut std::ffi::c_void;
        fn LoadIconW(instance: Hinstance, name: usize) -> *mut std::ffi::c_void;
        fn LoadImageW(
            instance: Hinstance,
            name: *const u16,
            kind: u32,
            cx: i32,
            cy: i32,
            load: u32,
        ) -> *mut std::ffi::c_void;
        fn DestroyIcon(icon: *mut std::ffi::c_void) -> i32;
        fn MessageBoxW(hwnd: Hwnd, text: *const u16, caption: *const u16, kind: u32) -> i32;
        fn BeginPaint(hwnd: Hwnd, paint: *mut PaintStruct) -> *mut std::ffi::c_void;
        fn EndPaint(hwnd: Hwnd, paint: *const PaintStruct) -> i32;
        fn SetTimer(hwnd: Hwnd, id: usize, ms: u32, proc: *mut std::ffi::c_void) -> usize;
        fn KillTimer(hwnd: Hwnd, id: usize) -> i32;
        fn SetProcessDPIAware() -> i32;
        fn GetDC(hwnd: Hwnd) -> *mut std::ffi::c_void;
        fn ReleaseDC(hwnd: Hwnd, hdc: *mut std::ffi::c_void) -> i32;
        fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
        fn AdjustWindowRectEx(rect: *mut Rect, style: u32, menu: i32, ex_style: u32) -> i32;
        fn MoveWindow(hwnd: Hwnd, x: i32, y: i32, w: i32, h: i32, repaint: i32) -> i32;
        fn SetWindowPos(
            hwnd: Hwnd,
            after: Hwnd,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            flags: u32,
        ) -> i32;
        fn InvalidateRect(hwnd: Hwnd, rect: *const Rect, erase: i32) -> i32;
        fn GetSysColor(index: i32) -> u32;
        fn SystemParametersInfoW(
            action: u32,
            param: u32,
            value: *mut std::ffi::c_void,
            win_ini: u32,
        ) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateSolidBrush(color: u32) -> *mut std::ffi::c_void;
        fn CreateFontW(
            height: i32,
            width: i32,
            escapement: i32,
            orientation: i32,
            weight: i32,
            italic: u32,
            underline: u32,
            strike_out: u32,
            charset: u32,
            out_precision: u32,
            clip_precision: u32,
            quality: u32,
            pitch_and_family: u32,
            face: *const u16,
        ) -> *mut std::ffi::c_void;
        fn DeleteObject(object: *mut std::ffi::c_void) -> i32;
        fn SetTextColor(hdc: *mut std::ffi::c_void, color: u32) -> u32;
        fn SetBkMode(hdc: *mut std::ffi::c_void, mode: i32) -> i32;
        fn FillRect(hdc: *mut std::ffi::c_void, rect: *const Rect, brush: *mut std::ffi::c_void)
            -> i32;
        fn GetStockObject(index: i32) -> *mut std::ffi::c_void;
        fn GetDeviceCaps(hdc: *mut std::ffi::c_void, index: i32) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> Hinstance;
        fn GetProcAddress(module: Hinstance, name: *const u8) -> *mut std::ffi::c_void;
        fn GetLastError() -> u32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: Hwnd,
            operation: *const u16,
            file: *const u16,
            params: *const u16,
            directory: *const u16,
            show: i32,
        ) -> *mut std::ffi::c_void;
    }

    fn wide(text: &str) -> Vec<u16> {
        OsStr::new(text).encode_wide().chain([0]).collect()
    }

    pub fn message_box(caption: &str, text: &str, error: bool) {
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                wide(text).as_ptr(),
                wide(caption).as_ptr(),
                if error { 0x10 } else { 0x40 },
            );
        }
    }

    fn scale(value: i32, dpi: u32) -> i32 {
        (value * dpi as i32 + 48) / 96
    }

    /// Conscience DPI par moniteur v2 si disponible (Windows
    /// 10 1703+), sinon conscience système : jamais de fenêtre
    /// floue ou tronquée sur un écran à 125/150 %.
    unsafe fn enable_dpi_awareness() {
        let user32 = GetModuleHandleW(wide("user32.dll").as_ptr());
        if !user32.is_null() {
            let proc = GetProcAddress(user32, b"SetProcessDpiAwarenessContext\0".as_ptr());
            if !proc.is_null() {
                let set_context: unsafe extern "system" fn(isize) -> i32 =
                    std::mem::transmute(proc);
                // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2
                if set_context(-4) != 0 {
                    return;
                }
            }
        }
        SetProcessDPIAware();
    }

    unsafe fn dpi_for(hwnd: Hwnd) -> u32 {
        let user32 = GetModuleHandleW(wide("user32.dll").as_ptr());
        if !user32.is_null() && !hwnd.is_null() {
            let proc = GetProcAddress(user32, b"GetDpiForWindow\0".as_ptr());
            if !proc.is_null() {
                let get_dpi: unsafe extern "system" fn(Hwnd) -> u32 =
                    std::mem::transmute(proc);
                let dpi = get_dpi(hwnd);
                if dpi >= 48 {
                    return dpi;
                }
            }
        }
        let hdc = GetDC(hwnd);
        if hdc.is_null() {
            return 96;
        }
        let dpi = GetDeviceCaps(hdc, LOGPIXELSX);
        ReleaseDC(hwnd, hdc);
        if dpi >= 48 {
            dpi as u32
        } else {
            96
        }
    }

    unsafe fn high_contrast() -> bool {
        let mut info = HighContrastW {
            cb_size: std::mem::size_of::<HighContrastW>() as u32,
            dw_flags: 0,
            lpsz_default_scheme: std::ptr::null_mut(),
        };
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            info.cb_size,
            &mut info as *mut HighContrastW as *mut std::ffi::c_void,
            0,
        ) != 0
            && info.dw_flags & HCF_HIGHCONTRASTON != 0
    }

    struct GuiState {
        args: Args,
        version: String,
        staging: PathBuf,
        install: PathBuf,
        action: SetupAction,
        running: bool,
        done_ok: bool,
        cancelled: bool,
        dots: usize,
        result: Option<Result<(), (u8, String)>>,
        expected: Vec<(String, [u8; 32])>,
        dpi: u32,
        high_contrast: bool,
        fonts: [Handle; 3],
        brush_header: Handle,
        brush_body: Handle,
        icon_big: Handle,
        icon_small: Handle,
        icon_static: Handle,
        icons_owned: bool,
    }

    static STATE: Mutex<Option<GuiState>> = Mutex::new(None);

    unsafe fn make_fonts(dpi: u32) -> [Handle; 3] {
        let face = wide("Segoe UI Variable");
        let make = |height: i32, weight: i32| {
            CreateFontW(
                -scale(height, dpi),
                0, 0, 0, weight, 0, 0, 0, 0, 0, 0, 0, 0,
                face.as_ptr(),
            ) as Handle
        };
        [make(40, 700), make(16, 400), make(14, 400)]
    }

    unsafe fn make_brushes(hc: bool) -> (Handle, Handle) {
        let header = if hc {
            GetSysColor(COLOR_BTNFACE)
        } else {
            ACCENT
        };
        let body = if hc { GetSysColor(COLOR_WINDOW) } else { WHITE };
        (
            CreateSolidBrush(header) as Handle,
            CreateSolidBrush(body) as Handle,
        )
    }

    /// Icônes panda de la fenêtre (grande, petite, bandeau)
    /// depuis le fichier staging vérifié ; repli sur la
    /// ressource embarquée id 1 si le fichier ne se charge pas.
    unsafe fn load_icons(staging: &Path, dpi: u32) -> (Handle, Handle, Handle, bool) {
        let path = staging.join(SETUP_ICON_NAME);
        let wide_path = wide(&path.to_string_lossy());
        let load = |size: i32| {
            LoadImageW(
                std::ptr::null_mut(),
                wide_path.as_ptr(),
                IMAGE_ICON,
                scale(size, dpi),
                scale(size, dpi),
                LR_LOADFROMFILE,
            ) as Handle
        };
        let (big, small, banner) = (load(32), load(16), load(104));
        if big != 0 && small != 0 && banner != 0 {
            return (big, small, banner, true);
        }
        for handle in [big, small, banner] {
            if handle != 0 {
                DestroyIcon(handle as *mut std::ffi::c_void);
            }
        }
        let embedded =
            LoadIconW(GetModuleHandleW(std::ptr::null()), 1) as Handle;
        (embedded, embedded, embedded, false)
    }

    unsafe fn apply_icons(hwnd: Hwnd, state: &GuiState) {
        if state.icon_big != 0 {
            SendMessageW(hwnd, WM_SETICON, 1, state.icon_big as Lparam);
        }
        if state.icon_small != 0 {
            SendMessageW(hwnd, WM_SETICON, 0, state.icon_small as Lparam);
        }
        let banner = GetDlgItem(hwnd, ID_ICON as i32);
        if !banner.is_null() && state.icon_static != 0 {
            SendMessageW(banner, STM_SETICON, state.icon_static, 0);
        }
    }

    unsafe fn delete_handle(handle: Handle) {
        if handle != 0 {
            DeleteObject(handle as *mut std::ffi::c_void);
        }
    }

    unsafe fn destroy_icons(state: &GuiState) {
        if state.icons_owned {
            for handle in [state.icon_big, state.icon_small, state.icon_static] {
                if handle != 0 {
                    DestroyIcon(handle as *mut std::ffi::c_void);
                }
            }
        }
    }

    pub fn run(
        args: &Args,
        _logger: &Logger,
        payload: &Payload,
        staging: &Path,
        install: &Path,
        action: &SetupAction,
        installed_version: Option<&str>,
    ) -> u8 {
        unsafe {
            enable_dpi_awareness();
            let instance = GetModuleHandleW(std::ptr::null());
            let class_name = wide("PandiaSetupWindow");
            let class = WndClassW {
                style: 0,
                lpfn_wnd_proc: Some(wnd_proc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: instance,
                // Icône panda posée par WM_SETICON dès la
                // création ; la classe ne porte pas l'icône
                // générique Windows.
                h_icon: std::ptr::null_mut(),
                h_cursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                hbr_background: GetStockObject(COLOR_WINDOW + 1),
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: class_name.as_ptr(),
            };
            // 1410 = classe déjà enregistrée (relance dans le
            // même processus) : pas une erreur.
            if RegisterClassW(&class) == 0 && GetLastError() != 1410 {
                message_box("Pandia", "Fenêtre d'installation impossible à créer.", true);
                return EXIT_SCRIPT;
            }
            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
            // Taille cliente exacte à 96 dpi d'abord, ajustée
            // au dpi réel juste après création.
            let mut rect = Rect {
                left: 0,
                top: 0,
                right: CLIENT_W,
                bottom: CLIENT_H,
            };
            AdjustWindowRectEx(&mut rect, style, 0, 0);
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                wide("Pandia").as_ptr(),
                style,
                i32::MIN, // CW_USEDEFAULT
                i32::MIN,
                rect.right - rect.left,
                rect.bottom - rect.top,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                instance,
                std::ptr::null_mut(),
            );
            if hwnd.is_null() {
                message_box("Pandia", "Fenêtre d'installation impossible à créer.", true);
                return EXIT_SCRIPT;
            }
            let dpi = dpi_for(hwnd);
            let hc = high_contrast();
            let (brush_header, brush_body) = make_brushes(hc);
            let (icon_big, icon_small, icon_static, icons_owned) =
                load_icons(staging, dpi);
            *STATE.lock().unwrap_or_else(|e| e.into_inner()) = Some(GuiState {
                args: args.clone(),
                version: payload.version.clone(),
                staging: staging.to_path_buf(),
                install: install.to_path_buf(),
                action: action.clone(),
                running: false,
                done_ok: false,
                cancelled: false,
                dots: 0,
                result: None,
                expected: payload
                    .entries
                    .iter()
                    .map(|e| (e.name.clone(), sha256(&e.data)))
                    .collect(),
                dpi,
                high_contrast: hc,
                fonts: make_fonts(dpi),
                brush_header,
                brush_body,
                icon_big,
                icon_small,
                icon_static,
                icons_owned,
            });
            let built = build_controls(hwnd, args, payload, install, action, installed_version);
            {
                let guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(state) = guard.as_ref() {
                    apply_icons(hwnd, state);
                }
            }
            if !built {
                DestroyWindow(hwnd);
                cleanup_resources();
                message_box("Pandia", "Fenêtre d'installation impossible à créer.", true);
                return EXIT_SCRIPT;
            }
            resize_to_dpi(hwnd, dpi);
            ShowWindow(hwnd, SW_SHOW);
            UpdateWindow(hwnd);
            set_focus(hwnd, ID_ACTION);
            let mut msg = Msg {
                hwnd: std::ptr::null_mut(),
                message: 0,
                w_param: 0,
                l_param: 0,
                time: 0,
                pt_x: 0,
                pt_y: 0,
            };
            loop {
                let got = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
                if got <= 0 {
                    break;
                }
                // Navigation dialogue : Tab, flèches, Entrée
                // (IDOK) et Échap (IDCANCEL) gérés par Windows.
                if IsDialogMessageW(hwnd, &mut msg) != 0 {
                    continue;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let code = {
                let guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
                match guard.as_ref() {
                    Some(state) => match &state.result {
                        Some(Ok(())) => EXIT_OK,
                        Some(Err((code, _))) => *code,
                        // Fermé sans rien lancer : annulation
                        // distincte d'un succès.
                        None => EXIT_CANCELLED,
                    },
                    None => EXIT_CANCELLED,
                }
            };
            cleanup_resources();
            code
        }
    }

    unsafe fn cleanup_resources() {
        if let Some(state) = STATE.lock().unwrap_or_else(|e| e.into_inner()).take() {
            for font in state.fonts {
                delete_handle(font);
            }
            delete_handle(state.brush_header);
            delete_handle(state.brush_body);
            destroy_icons(&state);
        }
    }

    unsafe fn resize_to_dpi(hwnd: Hwnd, dpi: u32) {
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut rect = Rect {
            left: 0,
            top: 0,
            right: scale(CLIENT_W, dpi),
            bottom: scale(CLIENT_H, dpi),
        };
        AdjustWindowRectEx(&mut rect, style, 0, 0);
        // SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            0,
            0,
            rect.right - rect.left,
            rect.bottom - rect.top,
            0x0002 | 0x0004 | 0x0010,
        );
        layout_controls(hwnd, dpi);
    }

    unsafe fn layout_controls(hwnd: Hwnd, dpi: u32) {
        let fonts = {
            let guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
            guard.as_ref().map(|state| state.fonts)
        };
        for (id, x, y, w, h, font_kind) in LAYOUT {
            let control = GetDlgItem(hwnd, *id as i32);
            if control.is_null() {
                continue;
            }
            MoveWindow(
                control,
                scale(*x, dpi),
                scale(*y, dpi),
                scale(*w, dpi),
                scale(*h, dpi),
                1,
            );
            if *font_kind >= 0 {
                if let Some(fonts) = fonts {
                    let font = fonts[*font_kind as usize];
                    if font != 0 {
                        SendMessageW(control, WM_SETFONT, font, 1);
                    }
                }
            }
        }
    }

    unsafe fn control(
        parent: Hwnd,
        class: &str,
        text: &str,
        style: u32,
        id: usize,
    ) -> Hwnd {
        CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            10,
            10,
            parent,
            id as *mut std::ffi::c_void,
            GetModuleHandleW(std::ptr::null()),
            std::ptr::null_mut(),
        )
    }

    unsafe fn build_controls(
        hwnd: Hwnd,
        args: &Args,
        payload: &Payload,
        install: &Path,
        action: &SetupAction,
        installed_version: Option<&str>,
    ) -> bool {
        let mut essential = Vec::new();
        essential.push(control(
            hwnd, "STATIC", "", SS_ICON | SS_CENTERIMAGE, ID_ICON,
        ));
        essential.push(control(hwnd, "STATIC", "Pandia", 0, ID_TITLE));
        let subtitle = if args.uninstall {
            match installed_version {
                Some(installed) => format!("Désinstaller Pandia {installed}"),
                None => "Désinstaller Pandia".to_string(),
            }
        } else {
            match action {
                SetupAction::Install => format!("Installer Pandia {}", payload.version),
                SetupAction::Update { from } => {
                    format!("Mettre à jour Pandia {from} → {}", payload.version)
                }
                SetupAction::Reinstall => {
                    format!("Réinstaller Pandia {}", payload.version)
                }
                _ => format!("Pandia {}", payload.version),
            }
        };
        essential.push(control(hwnd, "STATIC", &subtitle, 0, ID_SUBTITLE));

        let info = if matches!(action, SetupAction::Update { .. }) && !args.uninstall {
            // Mise a niveau : update.ps1 conserve raccourcis et
            // associations existants, aucun choix a refaire.
            format!(
                "Mise à niveau pour ton compte uniquement, sans droit \
                 administrateur, avec sauvegarde de l'ancienne version \
                 et retour arrière en cas d'échec. Tes raccourcis et \
                 associations actuels sont conservés.\n{}",
                install.display()
            )
        } else if args.uninstall {
            if installed_version.is_none() {
                "Installation partielle ou illisible détectée : seuls les \
                 fichiers et clés connus de Pandia seront retirés, tout \
                 le reste sera laissé intact et signalé. Tes réglages et \
                 ton historique sont conservés, sauf si tu coches la \
                 case ci-dessous."
                    .to_string()
            } else {
                "Retire Pandia de ton compte utilisateur. Tes réglages et ton \
                 historique sont conservés, sauf si tu coches la case ci-dessous."
                    .to_string()
            }
        } else {
            format!(
                "Installation pour ton compte uniquement, sans droit \
                 administrateur, dans :\n{}",
                install.display()
            )
        };
        essential.push(control(hwnd, "STATIC", &info, 0, ID_INFO));

        if matches!(action, SetupAction::Update { .. }) && !args.uninstall {
            // Aucune case : les choix existants sont conserves
            // par update.ps1, rien a cocher qui serait ignore.
        } else if args.uninstall {
            let purge = control(
                hwnd,
                "BUTTON",
                "&Supprimer aussi mes réglages et mon historique",
                BS_AUTOCHECKBOX | WS_TABSTOP,
                ID_PURGE,
            );
            essential.push(purge);
            if args.purge_data && !purge.is_null() {
                SendMessageW(purge, BM_SETCHECK, BST_CHECKED, 0);
            }
        } else {
            let assoc = control(
                hwnd,
                "BUTTON",
                "&Proposer Pandia dans « Ouvrir avec » (jamais forcé par défaut)",
                BS_AUTOCHECKBOX | WS_TABSTOP,
                ID_ASSOC,
            );
            let desktop = control(
                hwnd,
                "BUTTON",
                "Raccourci sur le &Bureau",
                BS_AUTOCHECKBOX | WS_TABSTOP,
                ID_DESKTOP,
            );
            let start = control(
                hwnd,
                "BUTTON",
                "Raccourci dans le menu &Démarrer",
                BS_AUTOCHECKBOX | WS_TABSTOP,
                ID_STARTMENU,
            );
            essential.extend([assoc, desktop, start]);
            for (hwnd_box, checked) in [
                (assoc, args.choices.associations),
                (desktop, args.choices.desktop_shortcut),
                (start, args.choices.start_menu_shortcut),
            ] {
                if checked && !hwnd_box.is_null() {
                    SendMessageW(hwnd_box, BM_SETCHECK, BST_CHECKED, 0);
                }
            }
        }

        essential.push(control(hwnd, "STATIC", "", 0, ID_STATUS));
        let action_label = if args.uninstall {
            "Désinstaller"
        } else {
            match action {
                SetupAction::Update { .. } => "Mettre à jour",
                SetupAction::Reinstall => "Réinstaller",
                _ => "Installer",
            }
        };
        essential.push(control(
            hwnd, "BUTTON", action_label, BS_DEFPUSHBUTTON | WS_TABSTOP, ID_ACTION,
        ));
        essential.push(control(
            hwnd, "BUTTON", "Annuler", WS_TABSTOP, ID_CANCEL,
        ));
        let launch = control(
            hwnd, "BUTTON", "Lancer Pandia", WS_TABSTOP, ID_LAUNCH,
        );
        essential.push(launch);
        if !launch.is_null() {
            EnableWindow(launch, 0);
        }
        essential.iter().all(|hwnd| !hwnd.is_null())
    }

    unsafe fn checked(parent: Hwnd, id: usize) -> bool {
        let hwnd = GetDlgItem(parent, id as i32);
        !hwnd.is_null() && SendMessageW(hwnd, BM_GETCHECK, 0, 0) == BST_CHECKED as Lresult
    }

    unsafe fn set_text(parent: Hwnd, id: usize, text: &str) {
        let hwnd = GetDlgItem(parent, id as i32);
        if !hwnd.is_null() {
            SetWindowTextW(hwnd, wide(text).as_ptr());
        }
    }

    unsafe fn set_enabled(parent: Hwnd, id: usize, enabled: bool) {
        let hwnd = GetDlgItem(parent, id as i32);
        if !hwnd.is_null() {
            EnableWindow(hwnd, if enabled { 1 } else { 0 });
        }
    }

    unsafe fn set_focus(parent: Hwnd, id: usize) {
        let hwnd = GetDlgItem(parent, id as i32);
        if !hwnd.is_null() && IsWindowEnabled(hwnd) != 0 {
            SetFocus(hwnd);
        }
    }

    fn start_work(hwnd: Hwnd) {
        let (args, version, staging, install, action, choices, purge, expected) = {
            let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
            let Some(state) = guard.as_mut() else { return };
            if state.running || state.done_ok {
                return;
            }
            state.running = true;
            state.cancelled = false;
            let choices = unsafe {
                Choices {
                    associations: checked(hwnd, ID_ASSOC),
                    desktop_shortcut: checked(hwnd, ID_DESKTOP),
                    start_menu_shortcut: checked(hwnd, ID_STARTMENU),
                }
            };
            let purge = unsafe { checked(hwnd, ID_PURGE) };
            (
                state.args.clone(),
                state.version.clone(),
                state.staging.clone(),
                state.install.clone(),
                state.action.clone(),
                choices,
                purge,
                state.expected.clone(),
            )
        };
        unsafe {
            for id in [ID_ASSOC, ID_DESKTOP, ID_STARTMENU, ID_PURGE, ID_ACTION, ID_CANCEL, ID_LAUNCH] {
                set_enabled(hwnd, id, false);
            }
            set_text(
                hwnd,
                ID_STATUS,
                if args.uninstall {
                    "Désinstallation en cours"
                } else {
                    "Installation en cours"
                },
            );
            SetTimer(hwnd, 1, 400, std::ptr::null_mut());
        }
        let hwnd_value = hwnd as usize;
        std::thread::spawn(move || {
            let mut run_args = args.clone();
            run_args.purge_data = purge;
            let result = match Logger::new(
                args.log_path.as_ref().map(PathBuf::from),
            ) {
                Ok(logger) => {
                    let outcome = run_and_verify(
                        &staging,
                        &expected,
                        &action,
                        &run_args,
                        choices,
                        &version,
                        &install,
                        &logger,
                    );
                    match (outcome, logger.failure()) {
                        (Ok(()), Some(error)) => Err((EXIT_LOG, error)),
                        (outcome, _) => outcome,
                    }
                }
                Err(error) => Err((EXIT_LOG, error)),
            };
            {
                let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
                if let Some(state) = guard.as_mut() {
                    state.result = Some(result);
                }
            }
            unsafe {
                PostMessageW(hwnd_value as Hwnd, WM_APP_DONE, 0, 0);
            }
        });
    }

    unsafe fn cancel_or_close(hwnd: Hwnd) {
        let running = {
            let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
            match guard.as_mut() {
                Some(state) => {
                    if !state.running && state.result.is_none() {
                        state.cancelled = true;
                    }
                    state.running
                }
                None => false,
            }
        };
        if running {
            // Jamais d'interruption en pleine copie : on
            // laisse le script finir (rollback compris).
            set_text(
                hwnd,
                ID_STATUS,
                "Patiente : l'opération en cours doit se terminer proprement.",
            );
        } else {
            DestroyWindow(hwnd);
        }
    }

    unsafe fn launch_pandia(hwnd: Hwnd) {
        let install = STATE
            .lock()
            .unwrap()
            .as_ref()
            .map(|s| s.install.clone());
        let Some(install) = install else { return };
        let exe = install.join("PandiaNeuf.exe");
        if !exe.is_file() {
            set_text(
                hwnd,
                ID_STATUS,
                "Pandia est installé mais son exécutable est introuvable : réinstalle pour réparer.",
            );
            set_focus(hwnd, ID_CANCEL);
            return;
        }
        let result = ShellExecuteW(
            hwnd,
            wide("open").as_ptr(),
            wide(&exe.to_string_lossy()).as_ptr(),
            std::ptr::null(),
            wide(&install.to_string_lossy()).as_ptr(),
            SW_SHOW,
        ) as usize;
        // ShellExecuteW rend une valeur <= 32 en cas d'échec :
        // le dire et garder la fenêtre, jamais fermer en
        // prétendant que Pandia s'est lancé.
        if result <= 32 {
            set_text(
                hwnd,
                ID_STATUS,
                &format!(
                    "Pandia n'a pas pu se lancer (code Windows {result}). Lance-le depuis le menu Démarrer."
                ),
            );
            set_focus(hwnd, ID_CANCEL);
            return;
        }
        DestroyWindow(hwnd);
    }

    unsafe fn refresh_theme(hwnd: Hwnd) {
        let hc = high_contrast();
        let (old_header, old_body) = {
            let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
            match guard.as_mut() {
                Some(state) => {
                    if state.high_contrast == hc {
                        return;
                    }
                    state.high_contrast = hc;
                    let (header, body) = make_brushes(hc);
                    (
                        std::mem::replace(&mut state.brush_header, header),
                        std::mem::replace(&mut state.brush_body, body),
                    )
                }
                None => return,
            }
        };
        delete_handle(old_header);
        delete_handle(old_body);
        InvalidateRect(hwnd, std::ptr::null(), 1);
    }

    unsafe fn apply_dpi(hwnd: Hwnd, dpi: u32, suggested: Option<Rect>) {
        if dpi < 48 {
            return;
        }
        let (old_fonts, old_icons, staging) = {
            let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
            match guard.as_mut() {
                Some(state) => {
                    state.dpi = dpi;
                    let old_fonts =
                        std::mem::replace(&mut state.fonts, make_fonts(dpi));
                    let (big, small, banner, owned) =
                        load_icons(&state.staging.clone(), dpi);
                    let old = (
                        state.icon_big,
                        state.icon_small,
                        state.icon_static,
                        state.icons_owned,
                    );
                    state.icon_big = big;
                    state.icon_small = small;
                    state.icon_static = banner;
                    state.icons_owned = owned;
                    (old_fonts, old, state.staging.clone())
                }
                None => return,
            }
        };
        let _ = staging;
        if let Some(rect) = suggested {
            // SWP_NOZORDER | SWP_NOACTIVATE
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                0x0004 | 0x0010,
            );
        } else {
            resize_to_dpi(hwnd, dpi);
        }
        layout_controls(hwnd, dpi);
        {
            let guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(state) = guard.as_ref() {
                apply_icons(hwnd, state);
            }
        }
        for font in old_fonts {
            delete_handle(font);
        }
        if old_icons.3 {
            for handle in [old_icons.0, old_icons.1, old_icons.2] {
                if handle != 0 {
                    DestroyIcon(handle as *mut std::ffi::c_void);
                }
            }
        }
        InvalidateRect(hwnd, std::ptr::null(), 1);
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: Hwnd,
        msg: u32,
        w_param: Wparam,
        l_param: Lparam,
    ) -> Lresult {
        match msg {
            WM_PAINT => {
                let mut paint = PaintStruct {
                    hdc: std::ptr::null_mut(),
                    f_erase: 0,
                    rc_paint: Rect {
                        left: 0,
                        top: 0,
                        right: 0,
                        bottom: 0,
                    },
                    f_restore: 0,
                    f_inc_update: 0,
                    rgb_reserved: [0; 32],
                };
                let hdc = BeginPaint(hwnd, &mut paint);
                if !hdc.is_null() {
                    let (dpi, brush) = {
                        let guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
                        guard
                            .as_ref()
                            .map(|s| (s.dpi, s.brush_header))
                            .unwrap_or((96, 0))
                    };
                    let mut client = Rect {
                        left: 0,
                        top: 0,
                        right: scale(CLIENT_W, dpi),
                        bottom: scale(CLIENT_H, dpi),
                    };
                    GetClientRect(hwnd, &mut client);
                    // Bandeau monochrome IINA (ou couleur système
                    // en contraste élevé), panda détouré dessus.
                    let header = Rect {
                        left: 0,
                        top: 0,
                        right: client.right,
                        bottom: scale(HEADER_H, dpi),
                    };
                    if brush != 0 {
                        FillRect(hdc, &header, brush as *mut std::ffi::c_void);
                    }
                }
                EndPaint(hwnd, &paint);
                0
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN => {
                let mut header_control = false;
                for id in [ID_TITLE, ID_SUBTITLE, ID_ICON] {
                    if GetDlgItem(hwnd, id as i32) == l_param as Hwnd {
                        header_control = true;
                    }
                }
                let (hc, brush_header, brush_body) = {
                    let guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
                    guard
                        .as_ref()
                        .map(|s| (s.high_contrast, s.brush_header, s.brush_body))
                        .unwrap_or((false, 0, 0))
                };
                let hdc = w_param as *mut std::ffi::c_void;
                SetBkMode(hdc, TRANSPARENT);
                if header_control {
                    SetTextColor(
                        hdc,
                        if hc { GetSysColor(COLOR_BTNTEXT) } else { WHITE },
                    );
                    brush_header as Lresult
                } else {
                    SetTextColor(
                        hdc,
                        if hc { GetSysColor(COLOR_WINDOWTEXT) } else { DARK },
                    );
                    brush_body as Lresult
                }
            }
            WM_COMMAND => {
                let id = w_param & 0xFFFF;
                match id {
                    // Entrée via IsDialogMessage.
                    IDOK => {
                        let action = GetDlgItem(hwnd, ID_ACTION as i32);
                        if !action.is_null() && IsWindowEnabled(action) != 0 {
                            start_work(hwnd);
                        }
                    }
                    // Échap via IsDialogMessage, ou Annuler/Fermer.
                    IDCANCEL | ID_CANCEL => cancel_or_close(hwnd),
                    ID_ACTION => start_work(hwnd),
                    ID_LAUNCH => launch_pandia(hwnd),
                    _ => {}
                }
                0
            }
            WM_TIMER => {
                let (running, uninstall, dots) = {
                    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
                    match guard.as_mut() {
                        Some(state) => {
                            state.dots = (state.dots + 1) % 4;
                            (state.running, state.args.uninstall, state.dots)
                        }
                        None => (false, false, 0),
                    }
                };
                if running {
                    let base = if uninstall {
                        "Désinstallation en cours"
                    } else {
                        "Installation en cours"
                    };
                    set_text(hwnd, ID_STATUS, &format!("{base}{}", ".".repeat(dots)));
                }
                0
            }
            WM_APP_DONE => {
                KillTimer(hwnd, 1);
                let (ok, uninstall, message) = {
                    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
                    match guard.as_mut() {
                        Some(state) => {
                            state.running = false;
                            match &state.result {
                                Some(Ok(())) => {
                                    state.done_ok = true;
                                    (
                                        true,
                                        state.args.uninstall,
                                        if state.args.uninstall {
                                            "Pandia a été désinstallé proprement.".to_string()
                                        } else {
                                            "Pandia est installé. Bon film !".to_string()
                                        },
                                    )
                                }
                                Some(Err((_, error))) => (
                                    false,
                                    state.args.uninstall,
                                    format!(
                                        "Échec : {error}\nSi Pandia est ouvert, ferme-le puis réessaie."
                                    ),
                                ),
                                None => (false, state.args.uninstall, String::new()),
                            }
                        }
                        None => (false, false, String::new()),
                    }
                };
                set_text(hwnd, ID_STATUS, &message);
                set_text(hwnd, ID_CANCEL, "Fermer");
                set_enabled(hwnd, ID_CANCEL, true);
                if ok {
                    for id in [ID_ASSOC, ID_DESKTOP, ID_STARTMENU, ID_PURGE, ID_ACTION] {
                        set_enabled(hwnd, id, false);
                    }
                    if !uninstall {
                        set_enabled(hwnd, ID_LAUNCH, true);
                        set_focus(hwnd, ID_LAUNCH);
                    } else {
                        set_focus(hwnd, ID_CANCEL);
                    }
                } else {
                    for id in [ID_ASSOC, ID_DESKTOP, ID_STARTMENU, ID_PURGE, ID_ACTION] {
                        set_enabled(hwnd, id, true);
                    }
                    set_focus(hwnd, ID_ACTION);
                }
                0
            }
            WM_DPICHANGED => {
                let dpi = (w_param & 0xFFFF) as u32;
                let suggested = if l_param != 0 {
                    Some(*(l_param as *const Rect))
                } else {
                    None
                };
                apply_dpi(hwnd, dpi, suggested);
                0
            }
            WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
                refresh_theme(hwnd);
                DefWindowProcW(hwnd, msg, w_param, l_param)
            }
            WM_CLOSE => {
                cancel_or_close(hwnd);
                0
            }
            WM_DESTROY => {
                KillTimer(hwnd, 1);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, w_param, l_param),
        }
    }
}
