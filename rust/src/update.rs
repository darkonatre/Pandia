//! Mise à jour temporaire (développement) : bouton « Mettre à jour »
//! qui tire `main` depuis GitHub, recompile en release et relance
//! Pandia tout seul. À remplacer plus tard par une vraie mise à
//! jour par installateur téléchargé, pour les autres utilisateurs.
//!
//! Garde-fous : jamais d'écrasement de modifications locales,
//! jamais de `git clean`, jamais de `reset`. Si la compilation
//! échoue, l'ancienne version est relancée : l'utilisateur n'est
//! jamais bloqué sans lecteur. Et si le code a déjà été téléchargé
//! mais que l'exécutable en cours est plus ancien (compilation ou
//! relance échouée la fois précédente), le bouton propose quand
//! même la recompilation : il compare le hash compilé dans l'exe
//! (`PANDIA_GIT_HASH`) au code local et à `origin/main`, pas
//! seulement le code local à GitHub.
//!
//! Chaque étape est journalisée dans `%TEMP%\pandia-update.log`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Drapeaux de création Windows d'un processus qui doit survivre à
/// son parent. `DETACHED_PROCESS` seul ne suffit pas quand le
/// parent tourne dans un Job Object (cas de `cargo run`, qui place
/// l'application dans un job tué à sa sortie) : sans
/// `CREATE_BREAKAWAY_FROM_JOB`, l'assistant de mise à jour et la
/// nouvelle version relancée sont tués avec le job. Fonction pure,
/// testée ; les valeurs sont celles de l'API Windows.
pub fn detached_creation_flags(breakaway: bool) -> u32 {
    const DETACHED: u32 = 0x0000_0008;
    const NEW_GROUP: u32 = 0x0000_0200;
    const BREAKAWAY: u32 = 0x0100_0000;
    if breakaway {
        BREAKAWAY | NEW_GROUP | DETACHED
    } else {
        NEW_GROUP | DETACHED
    }
}

/// Décision de mise à jour, fonction pure et testée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateDecision {
    /// Exe, code local et GitHub sont alignés : rien à faire.
    UpToDate,
    /// GitHub a avancé : tirer puis compiler.
    PullAndBuild,
    /// Code déjà téléchargé mais exe plus ancien (échec précédent) :
    /// recompiler sans tirer, sinon le bouton resterait bloqué sur
    /// « Déjà à jour » avec un ancien programme.
    RebuildOnly,
}

/// `compiled` est le hash court injecté à la compilation
/// (`PANDIA_GIT_HASH`), `local` et `remote` les hash complets de
/// HEAD et `origin/main`. Un hash compilé inconnu ou absent ne
/// prouve rien : on recompile pour réaligner l'exe sur le code.
pub fn decide(compiled: &str, local: &str, remote: &str) -> UpdateDecision {
    if local != remote {
        return UpdateDecision::PullAndBuild;
    }
    let compiled = compiled.trim();
    if compiled.is_empty() || compiled == "inconnu" || !local.starts_with(compiled) {
        return UpdateDecision::RebuildOnly;
    }
    UpdateDecision::UpToDate
}

/// Racine du dépôt déduite du chemin de l'exécutable : on remonte
/// jusqu'à trouver `.git` et `rust/Cargo.toml`. Aucun chemin codé
/// en dur (le dépôt peut vivre ailleurs que `D:\dev\Pandia`).
pub fn repo_root_from(exe: &Path) -> Option<PathBuf> {
    exe.ancestors()
        .skip(1)
        .find(|d| d.join(".git").exists() && d.join("rust/Cargo.toml").exists())
        .map(Path::to_path_buf)
}

pub fn repo_root() -> Option<PathBuf> {
    repo_root_from(&std::env::current_exe().ok()?)
}

/// Arguments du mode assistant : `--self-update <pid> <repo>`.
pub fn parse_self_update(args: &[String]) -> Option<(u32, PathBuf)> {
    let i = args.iter().position(|a| a == "--self-update")?;
    let pid: u32 = args.get(i + 1)?.parse().ok()?;
    let repo = PathBuf::from(args.get(i + 2)?);
    Some((pid, repo))
}

// --- Journal %TEMP%\pandia-update.log ---

pub fn log_path() -> PathBuf {
    std::env::temp_dir().join("pandia-update.log")
}

pub fn log_line(message: &str) {
    let path = log_path();
    // Journal borné : au-delà de 256 Kio, on repart d'un fichier
    // neuf plutôt que de laisser grossir sans fin.
    if std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0) > 256 * 1024 {
        let _ = std::fs::write(&path, "");
    }
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(f, "[{secs}] {message}");
    }
}

/// Au démarrage : si la dernière mise à jour journalisée a échoué
/// il y a moins de 24 h, un statut visible l'explique, au lieu de
/// laisser l'utilisateur deviner pourquoi rien n'a changé.
pub fn last_failure_notice() -> Option<String> {
    let path = log_path();
    let modified = std::fs::metadata(&path).ok()?.modified().ok()?;
    if modified.elapsed().ok()? > std::time::Duration::from_secs(24 * 3600) {
        return None;
    }
    let content = std::fs::read_to_string(&path).ok()?;
    let last_failure = content.rfind("ÉCHEC");
    let last_success = content.rfind("SUCCÈS");
    match (last_failure, last_success) {
        (Some(f), Some(s)) if s > f => None,
        (Some(_), _) => Some(
            "Dernière mise à jour échouée : recliquer Mettre à jour pour réessayer.".into(),
        ),
        _ => None,
    }
}

// --- Résolution git/cargo même si PATH est incomplet ---

fn program_candidates(prog: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let env_path = |var: &str, rest: &str| {
        std::env::var_os(var).map(|v| PathBuf::from(v).join(rest))
    };
    match prog {
        "cargo" => {
            if let Some(p) = env_path("CARGO_HOME", "bin/cargo.exe") {
                out.push(p);
            }
            if let Some(p) = env_path("USERPROFILE", ".cargo/bin/cargo.exe") {
                out.push(p);
            }
            if let Some(p) = env_path("HOME", ".cargo/bin/cargo") {
                out.push(p);
            }
        }
        "git" => {
            out.push(PathBuf::from(r"C:\Program Files\Git\cmd\git.exe"));
            out.push(PathBuf::from(r"C:\Program Files\Git\bin\git.exe"));
            if let Some(p) = env_path("LOCALAPPDATA", r"Programs\Git\cmd\git.exe") {
                out.push(p);
            }
        }
        "tasklist" => {
            if let Some(p) = env_path("SystemRoot", r"System32\tasklist.exe") {
                out.push(p);
            }
        }
        _ => {}
    }
    out
}

/// Cherche `prog` dans `path_var` (avec extensions Windows), puis
/// dans les emplacements connus. Fonction pure sur ses entrées,
/// testée ; l'existence des fichiers est le seul accès disque.
pub fn resolve_in(prog: &str, path_var: Option<&std::ffi::OsStr>, extra: &[PathBuf]) -> PathBuf {
    if prog.contains('/') || prog.contains('\\') {
        return PathBuf::from(prog);
    }
    let names: Vec<String> = if cfg!(windows) {
        vec![
            format!("{prog}.exe"),
            format!("{prog}.cmd"),
            format!("{prog}.bat"),
            prog.to_string(),
        ]
    } else {
        vec![prog.to_string()]
    };
    if let Some(path_var) = path_var {
        for dir in std::env::split_paths(path_var) {
            for name in &names {
                let candidate = dir.join(name);
                if candidate.is_file() {
                    return candidate;
                }
            }
        }
    }
    for candidate in extra {
        if candidate.is_file() {
            return candidate.clone();
        }
    }
    PathBuf::from(prog)
}

fn resolve_program(prog: &str) -> PathBuf {
    resolve_in(
        prog,
        std::env::var_os("PATH").as_deref(),
        &program_candidates(prog),
    )
}

fn command(dir: &Path, prog: &str, args: &[&str]) -> Command {
    let resolved = resolve_program(prog);
    let mut cmd = Command::new(&resolved);
    cmd.args(args).current_dir(dir);
    // Le dossier de l'outil résolu passe devant PATH : cargo
    // retrouve rustc à côté de lui, git ses auxiliaires, même si
    // le PATH de la session est incomplet.
    if let Some(parent) = resolved.parent().filter(|p| !p.as_os_str().is_empty()) {
        let mut paths = vec![parent.to_path_buf()];
        if let Some(path_var) = std::env::var_os("PATH") {
            paths.extend(std::env::split_paths(&path_var));
        }
        if let Ok(joined) = std::env::join_paths(paths) {
            cmd.env("PATH", joined);
        }
    }
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn command_failure(prog: &str, args: &[&str], out: &std::process::Output) -> String {
    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
    let detail = if err.is_empty() {
        format!("{prog} a échoué (code {:?}).", out.status.code())
    } else {
        err
    };
    log_line(&format!(
        "INFO Échec commande {prog} {} : {detail}",
        args.join(" ")
    ));
    detail
}

fn run(dir: &Path, prog: &str, args: &[&str]) -> Result<String, String> {
    let out = command(dir, prog, args).output().map_err(|e| {
        let detail = format!("{prog} introuvable : {e}");
        log_line(&format!(
            "INFO Échec commande {prog} {} : {detail}",
            args.join(" ")
        ));
        detail
    })?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        Err(command_failure(prog, args, &out))
    }
}

/// Comme `run`, mais borné dans le temps. Réservé aux commandes
/// réseau de vérification (`git fetch`) : sans borne, un réseau
/// muet ou une demande d'identifiants laisserait le bouton
/// « Mettre à jour » occupé indéfiniment. `GIT_TERMINAL_PROMPT=0`
/// interdit en plus toute question interactive de git.
fn run_with_timeout(
    dir: &Path,
    prog: &str,
    args: &[&str],
    timeout: std::time::Duration,
) -> Result<String, String> {
    let mut cmd = command(dir, prog, args);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0");
    let mut child = cmd.spawn().map_err(|e| {
        let detail = format!("{prog} introuvable : {e}");
        log_line(&format!(
            "INFO Échec commande {prog} {} : {detail}",
            args.join(" ")
        ));
        detail
    })?;
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => {
                let out = child.wait_with_output().map_err(|e| {
                    let detail = format!("{prog} sortie illisible : {e}");
                    log_line(&format!(
                        "INFO Échec commande {prog} {} : {detail}",
                        args.join(" ")
                    ));
                    detail
                })?;
                return if out.status.success() {
                    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
                } else {
                    Err(command_failure(prog, args, &out))
                };
            }
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                let detail = format!(
                    "{prog} {} sans réponse après {} s : commande arrêtée.",
                    args.join(" "),
                    timeout.as_secs()
                );
                log_line(&format!("INFO Échec commande : {detail}"));
                return Err(detail);
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let detail = format!("{prog} invérifiable : {e}");
                log_line(&format!(
                    "INFO Échec commande {prog} {} : {detail}",
                    args.join(" ")
                ));
                return Err(detail);
            }
        }
    }
}

/// Comme `run`, mais journalise début, sortie complète et erreur
/// exacte : c'est ce qui manquait pour comprendre un échec chez
/// l'utilisateur sans lui demander de manipulations.
fn run_logged(dir: &Path, prog: &str, args: &[&str], label: &str) -> Result<String, String> {
    log_line(&format!(
        "INFO {label} : {} {} (dossier {})",
        resolve_program(prog).display(),
        args.join(" "),
        dir.display()
    ));
    let out = command(dir, prog, args).output().map_err(|e| {
        let detail = format!("{prog} introuvable : {e}");
        log_line(&format!("INFO {label} échec de lancement : {detail}"));
        detail
    })?;
    let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if !stdout.is_empty() {
        log_line(&format!("INFO {label} sortie : {stdout}"));
    }
    if !stderr.is_empty() {
        log_line(&format!("INFO {label} stderr : {stderr}"));
    }
    if out.status.success() {
        log_line(&format!("INFO {label} terminé avec succès."));
        Ok(stdout)
    } else {
        let detail = if stderr.is_empty() { stdout } else { stderr };
        Err(if detail.is_empty() {
            format!("{label} a échoué (code {:?}).", out.status.code())
        } else {
            format!("{label} a échoué : {detail}")
        })
    }
}

/// Vérifie sans rien modifier, en comparant exe compilé, code
/// local et GitHub. Refuse si des modifications locales existent :
/// on n'écrase jamais le travail en cours. Sans réseau, si le
/// code local est déjà plus récent que l'exe, la recompilation
/// reste proposée : réparer ne doit pas dépendre de GitHub.
pub fn update_decision(repo: &Path, compiled_hash: &str) -> Result<UpdateDecision, String> {
    log_line(&format!(
        "INFO Vérification : exe compilé {compiled_hash}, dépôt {}",
        repo.display()
    ));
    if !run(repo, "git", &["status", "--porcelain"])?.is_empty() {
        let message =
            "Modifications locales présentes : mise à jour annulée, rien n'a été touché.";
        log_line(&format!("INFO Vérification refusée : {message}"));
        return Err(message.into());
    }
    let local = run(repo, "git", &["rev-parse", "HEAD"])?;
    // Fetch borné à 20 s : le bouton ne reste jamais bloqué sur
    // un réseau muet, l'échec est journalisé puis traité comme
    // hors ligne ci-dessous.
    let fetch = run_with_timeout(
        repo,
        "git",
        &["fetch", "origin", "main"],
        std::time::Duration::from_secs(20),
    );
    let remote = match &fetch {
        Ok(_) => run(repo, "git", &["rev-parse", "origin/main"])?,
        Err(e) => {
            log_line(&format!("INFO Vérification GitHub impossible : {e}"));
            // Hors ligne : seul l'écart exe/code local est connu.
            let decision = decide(compiled_hash, &local, &local);
            log_line(&format!(
                "INFO Vérification hors ligne : local {local}, décision {decision:?}"
            ));
            return if decision == UpdateDecision::RebuildOnly {
                Ok(decision)
            } else {
                Err(format!("Vérification GitHub impossible : {e}"))
            };
        }
    };
    let decision = decide(compiled_hash, &local, &remote);
    log_line(&format!(
        "INFO Vérification : local {local}, origin/main {remote}, décision {decision:?}"
    ));
    Ok(decision)
}

fn is_stale_updater_artifact(name: &str, suffix: &str, current_pid: u32) -> bool {
    let Some(pid) = name
        .strip_prefix("pandia-updater-")
        .and_then(|rest| rest.strip_suffix(suffix))
    else {
        return false;
    };
    !pid.is_empty()
        && pid.bytes().all(|b| b.is_ascii_digit())
        && pid.parse::<u32>().map(|p| p != current_pid).unwrap_or(false)
}

/// Nom d'assistant temporaire reconnu pour le nettoyage :
/// `pandia-updater-<pid>.exe`, pid uniquement numérique. Tout
/// autre fichier du dossier temporaire est intouchable.
pub fn is_stale_helper_name(name: &str, current_pid: u32) -> bool {
    is_stale_updater_artifact(name, ".exe", current_pid)
}

/// Même motif pour les handshakes orphelins
/// `pandia-updater-<pid>.ready` : un assistant tué avant la fin
/// de l'attente du parent laissait le sien derrière lui pour
/// toujours. Le handshake du processus courant est intouchable.
pub fn is_stale_ready_name(name: &str, current_pid: u32) -> bool {
    is_stale_updater_artifact(name, ".ready", current_pid)
}

/// Nettoie les assistants temporaires abandonnés (un par mise à
/// jour, jamais supprimés sinon) et leurs handshakes `.ready`
/// orphelins. Sûr : uniquement les motifs exacts
/// ci-dessus, jamais l'assistant du processus courant, uniquement
/// les fichiers plus vieux que `max_age` (24 h en production : une
/// mise à jour en cours n'est jamais touchée), erreurs ignorées
/// (un assistant encore verrouillé par Windows reste en place).
pub fn cleanup_stale_helpers_in(
    dir: &Path,
    current_pid: u32,
    max_age: std::time::Duration,
) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !is_stale_helper_name(name, current_pid) && !is_stale_ready_name(name, current_pid) {
            continue;
        }
        let old_enough = entry
            .metadata()
            .and_then(|m| m.modified())
            .map(|modified| {
                modified.elapsed().map(|age| age >= max_age).unwrap_or(false)
            })
            .unwrap_or(false);
        if old_enough && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

fn cleanup_stale_helpers(current_pid: u32) {
    let removed = cleanup_stale_helpers_in(
        &std::env::temp_dir(),
        current_pid,
        std::time::Duration::from_secs(24 * 3600),
    );
    if removed > 0 {
        log_line(&format!(
            "INFO Nettoyage : {removed} ancien(s) fichier(s) temporaire(s) de mise à jour supprimé(s)."
        ));
    }
}

/// Lance un processus détaché qui doit survivre à Pandia
/// (assistant de mise à jour, relance de la nouvelle version) :
/// un seul endroit pour les drapeaux Windows, les flux standard
/// coupés (aucun handle hérité de la console `cargo run`, qui
/// retiendrait sinon le processus), et le repli journalisé si
/// Windows refuse `CREATE_BREAKAWAY_FROM_JOB` (job sans droit de
/// sortie) : on retente sans, plutôt que de ne rien lancer.
fn spawn_detached(cmd: &mut Command, label: &str) -> Result<Child, String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        let flags = detached_creation_flags(true);
        cmd.creation_flags(flags);
        match cmd.spawn() {
            Ok(child) => {
                log_line(&format!(
                    "INFO {label} lancé détaché : pid {}, drapeaux 0x{flags:08X} (sortie du Job Object demandée).",
                    child.id()
                ));
                return Ok(child);
            }
            Err(e) => {
                let fallback = detached_creation_flags(false);
                log_line(&format!(
                    "INFO {label} : sortie du Job Object refusée ({e}), nouvel essai sans breakaway, drapeaux 0x{fallback:08X}."
                ));
                cmd.creation_flags(fallback);
                return cmd.spawn().map(|child| {
                    log_line(&format!(
                        "INFO {label} lancé détaché sans breakaway : pid {}.",
                        child.id()
                    ));
                    child
                }).map_err(|e| format!("{label} impossible à lancer : {e}"));
            }
        }
    }
    #[cfg(not(windows))]
    {
        cmd.spawn()
            .map(|child| {
                log_line(&format!("INFO {label} lancé détaché : pid {}.", child.id()));
                child
            })
            .map_err(|e| format!("{label} impossible à lancer : {e}"))
    }
}

/// Fichier de handshake : l'assistant y écrit son PID dès son
/// démarrage, le parent attend cette preuve avant de se fermer.
/// Sans elle, fermer Pandia sur un assistant jamais démarré
/// (antivirus, copie bloquée) laisserait l'utilisateur sans rien.
pub fn handshake_path_in(dir: &Path, parent_pid: u32) -> PathBuf {
    dir.join(format!("pandia-updater-{parent_pid}.ready"))
}

fn handshake_path(parent_pid: u32) -> PathBuf {
    handshake_path_in(&std::env::temp_dir(), parent_pid)
}

/// Contenu du handshake : le PID de l'assistant, rien d'autre.
pub fn parse_handshake(content: &str) -> Option<u32> {
    content.trim().parse().ok()
}

/// Lance l'assistant de mise à jour : copie de l'exe courant dans
/// le dossier temporaire (Windows verrouille l'exe en cours, la
/// copie temporaire peut donc attendre, tirer, compiler et
/// relancer sans verrou), puis l'appelant ferme Pandia. Nom
/// unique par processus : une copie précédente encore en cours
/// ne bloque pas la copie.
pub fn spawn_updater(repo: &Path) -> Result<u32, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let pid = std::process::id();
    cleanup_stale_helpers(pid);
    let helper = std::env::temp_dir().join(format!("pandia-updater-{pid}.exe"));
    let handshake = handshake_path(pid);
    // Un handshake d'une tentative précédente ne prouve rien.
    let _ = std::fs::remove_file(&handshake);
    log_line(&format!(
        "INFO Début mise à jour : exe {}, assistant {}, pid {pid}, dépôt {}",
        exe.display(),
        helper.display(),
        repo.display()
    ));
    std::fs::copy(&exe, &helper).map_err(|e| {
        let message = format!("Assistant de mise à jour impossible à préparer : {e}");
        log_line(&format!("ÉCHEC {message}"));
        message
    })?;
    let mut cmd = Command::new(&helper);
    cmd.arg("--self-update").arg(pid.to_string()).arg(repo);
    let mut child = spawn_detached(&mut cmd, "Assistant de mise à jour").map_err(|e| {
        log_line(&format!("ÉCHEC {e}"));
        e
    })?;
    let assistant_pid = child.id();
    // Handshake : attendre que l'assistant écrive son PID avant de
    // fermer Pandia. Assistant mort ou muet après 15 s : on arrête
    // tout, Pandia reste ouvert, l'utilisateur peut réessayer.
    for _ in 0..150 {
        if let Ok(content) = std::fs::read_to_string(&handshake) {
            if parse_handshake(&content) == Some(assistant_pid) {
                log_line(&format!(
                    "INFO Handshake assistant reçu : pid {assistant_pid} vivant, Pandia va se fermer."
                ));
                return Ok(assistant_pid);
            }
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                let message = format!(
                    "Assistant de mise à jour mort dès le démarrage (pid {assistant_pid}, statut {status})."
                );
                log_line(&format!("ÉCHEC {message}"));
                return Err(message);
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(e) => {
                let message =
                    format!("Assistant de mise à jour invérifiable (pid {assistant_pid}) : {e}");
                log_line(&format!("ÉCHEC {message}"));
                return Err(message);
            }
        }
    }
    let _ = child.kill();
    let message = format!(
        "Assistant de mise à jour sans handshake après 15 s (pid {assistant_pid}) : mise à jour annulée, Pandia reste ouvert."
    );
    log_line(&format!("ÉCHEC {message}"));
    Err(message)
}

/// Vrai si une ligne `tasklist` contient exactement ce PID comme
/// jeton entier, pas comme morceau d'un autre nombre.
pub fn tasklist_contains_pid(output: &str, pid: u32) -> bool {
    let wanted = pid.to_string();
    output
        .lines()
        .any(|line| line.split_whitespace().any(|token| token == wanted))
}

fn process_alive(pid: u32) -> bool {
    #[cfg(windows)]
    {
        let mut cmd = Command::new(resolve_program("tasklist"));
        cmd.args(["/FI", &format!("PID eq {pid}"), "/NH"]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        match cmd.output() {
            Ok(out) => tasklist_contains_pid(&String::from_utf8_lossy(&out.stdout), pid),
            // tasklist invérifiable : supposer vivant plutôt que
            // compiler/remplacer sous un Pandia encore ouvert.
            Err(_) => true,
        }
    }
    #[cfg(not(windows))]
    {
        Command::new("kill")
            .args(["-0", &pid.to_string()])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

fn exe_name() -> &'static str {
    if cfg!(windows) {
        "pandia-prototype.exe"
    } else {
        "pandia-prototype"
    }
}

fn app_exe(repo: &Path) -> PathBuf {
    repo.join("rust/target/release").join(exe_name())
}

/// Dossier de compilation séparé : compiler directement dans
/// `target/release` échoue ou reste prisonnier tant que l'ancien
/// exe y est verrouillé (ou tenu par le Job Object de
/// `cargo run`). Le staging vit sous `rust/target/` (ignoré par
/// git, donc jamais vu comme modification locale) et garde son
/// cache de dépendances d'une mise à jour à l'autre.
pub fn staging_target_dir(repo: &Path) -> PathBuf {
    repo.join("rust/target/update-staging")
}

pub fn staged_exe(repo: &Path) -> PathBuf {
    staging_target_dir(repo).join("release").join(exe_name())
}

/// Sauvegarde de l'ancien exe, pour revenir en arrière si la
/// nouvelle version meurt dès la relance.
pub fn previous_exe(repo: &Path) -> PathBuf {
    let name = if cfg!(windows) {
        "pandia-prototype.previous.exe"
    } else {
        "pandia-prototype.previous"
    };
    repo.join("rust/target/release").join(name)
}

fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    }
}

/// Remplace l'exe installé par celui du staging, Pandia fermé :
/// sauvegarde de l'ancien, copie en `.new` dans le même dossier,
/// puis renommage. Tout échec restaure l'ancien exe en place.
fn install_staged_exe(repo: &Path) -> Result<Option<PathBuf>, String> {
    let staged = staged_exe(repo);
    if !staged.is_file() {
        return Err(format!(
            "Exécutable compilé introuvable dans le staging : {}",
            staged.display()
        ));
    }
    let target = app_exe(repo);
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Dossier de destination impossible à créer : {e}"))?;
    }
    let backup = if target.is_file() {
        let previous = previous_exe(repo);
        std::fs::copy(&target, &previous).map_err(|e| {
            format!("Sauvegarde de l'ancien exécutable impossible : {e}")
        })?;
        log_line(&format!(
            "INFO Ancien exécutable sauvegardé : {}",
            previous.display()
        ));
        Some(previous)
    } else {
        None
    };
    let incoming = target.with_extension("exe.new");
    let installed = (|| -> Result<(), String> {
        std::fs::copy(&staged, &incoming)
            .map_err(|e| format!("Copie du nouvel exécutable impossible : {e}"))?;
        if target.exists() {
            std::fs::remove_file(&target)
                .map_err(|e| format!("Ancien exécutable impossible à retirer : {e}"))?;
        }
        std::fs::rename(&incoming, &target)
            .map_err(|e| format!("Nouvel exécutable impossible à mettre en place : {e}"))
    })();
    if let Err(e) = installed {
        let _ = std::fs::remove_file(&incoming);
        if let Some(previous) = &backup {
            let _ = std::fs::copy(previous, &target);
        }
        return Err(e);
    }
    log_line(&format!(
        "INFO Nouvel exécutable en place : {}",
        target.display()
    ));
    Ok(backup)
}

fn restore_previous_exe(repo: &Path, backup: &Path) -> Result<(), String> {
    let target = app_exe(repo);
    let incoming = target.with_extension("exe.new");
    std::fs::copy(backup, &incoming)
        .map_err(|e| format!("Restauration de l'ancien exécutable impossible : {e}"))?;
    if target.exists() {
        std::fs::remove_file(&target)
            .map_err(|e| format!("Exécutable défaillant impossible à retirer : {e}"))?;
    }
    std::fs::rename(&incoming, &target)
        .map_err(|e| format!("Ancien exécutable impossible à remettre en place : {e}"))
}

/// Fenêtre de vérification d'une relance : assez longue pour
/// attraper une mort différée (DLL manquante, job qui tue après
/// coup), assez courte pour ne pas retarder le verdict.
pub const RELAUNCH_VERIFY_WINDOW: std::time::Duration = std::time::Duration::from_secs(5);

/// Relance Pandia détaché (même fonction que l'assistant : sortie
/// du Job Object, flux coupés), chemin absolu, dossier courant
/// `rust/` où vit `libmpv-2.dll`, puis vérifie pendant 5 s que le
/// nouveau processus reste vivant. Un spawn accepté ne prouve
/// rien : l'ancien bug relançait un processus tué aussitôt par
/// le job, sans que personne le voie.
///
/// Source principale : `try_wait` sur le handle enfant, qui sait
/// sans ambiguïté si NOTRE processus tourne encore. `tasklist`
/// n'est qu'un contrôle secondaire journalisé : s'il ne voit pas
/// le PID alors que `try_wait` dit « toujours en cours » (sortie
/// localisée, PID réutilisé, lecture ratée), on ne conclut pas à
/// un échec et on ne restaure surtout pas l'ancien exe par-dessus
/// une nouvelle version vivante.
fn relaunch_verified(repo: &Path, label: &str) -> Result<u32, String> {
    let exe = absolute(&app_exe(repo));
    if !exe.is_file() {
        return Err(format!("Exécutable introuvable : {}", exe.display()));
    }
    let workdir = absolute(&repo.join("rust"));
    log_line(&format!(
        "INFO Relance {label} : {} (dossier {})",
        exe.display(),
        workdir.display()
    ));
    let mut cmd = Command::new(&exe);
    cmd.current_dir(&workdir);
    let mut child = spawn_detached(&mut cmd, &format!("Relance {label}"))
        .map_err(|e| format!("Relance {label} impossible ({}) : {e}", exe.display()))?;
    let pid = child.id();
    let deadline = std::time::Instant::now() + RELAUNCH_VERIFY_WINDOW;
    let mut try_wait_error: Option<String>;
    loop {
        match child.try_wait() {
            Ok(None) => try_wait_error = None,
            Ok(Some(status)) => {
                return Err(format!(
                    "Relance {label} : pid {pid} mort pendant la fenêtre de vérification de 5 s (statut {status})."
                ));
            }
            Err(e) => try_wait_error = Some(e.to_string()),
        }
        if std::time::Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    match try_wait_error {
        // try_wait fait foi : processus toujours en cours après
        // 5 s, relance vérifiée. tasklist absent ou douteux ne
        // déclenche aucun retour en arrière.
        None => {
            if process_alive(pid) {
                log_line(&format!(
                    "INFO Relance {label} vérifiée : pid {pid} toujours vivant après 5 s (try_wait et tasklist d'accord)."
                ));
            } else {
                log_line(&format!(
                    "INFO Relance {label} vérifiée : pid {pid} toujours en cours après 5 s selon try_wait ; tasklist ne le voit pas, contrôle douteux ignoré, aucun retour en arrière."
                ));
            }
            Ok(pid)
        }
        // try_wait lui-même en erreur : tasklist devient le seul
        // témoin. Vivant après 5 s = vérifié ; absent = échec.
        Some(e) if process_alive(pid) => {
            log_line(&format!(
                "INFO Relance {label} vérifiée : pid {pid} vivant après 5 s selon tasklist (try_wait en erreur : {e})."
            ));
            Ok(pid)
        }
        Some(e) => Err(format!(
            "Relance {label} : pid {pid} invérifiable après 5 s (try_wait : {e} ; tasklist ne le voit pas)."
        )),
    }
}

/// Échec de mise à jour : relancer l'ancienne version et le
/// prouver, journaliser l'échec en dernier pour le statut au
/// prochain démarrage.
fn fail_and_relaunch_old(repo: &Path, error: &str) {
    match relaunch_verified(repo, "ancienne version") {
        Ok(pid) => log_line(&format!(
            "ÉCHEC {error} Ancienne version relancée et vérifiée (pid {pid}) ; le bouton reproposera la recompilation."
        )),
        Err(relaunch_error) => log_line(&format!(
            "ÉCHEC {error} {relaunch_error}"
        )),
    }
}

/// Mode assistant, exécuté par la copie temporaire : handshake,
/// attente de la fermeture de Pandia, tirage de `main`,
/// compilation dans le staging, remplacement de l'exe, relance
/// vérifiée. En cas d'échec, l'ancienne version est restaurée et
/// relancée ; au prochain lancement, le bouton reproposera la
/// recompilation grâce au hash compilé.
pub fn run_self_update(pid: u32, repo: &Path) {
    let assistant_pid = std::process::id();
    // Handshake avant tout : le parent ne se ferme que sur cette
    // preuve que l'assistant tourne vraiment.
    let handshake = handshake_path(pid);
    if let Err(e) = std::fs::write(&handshake, assistant_pid.to_string()) {
        log_line(&format!(
            "ÉCHEC Handshake assistant impossible à écrire ({}) : {e}",
            handshake.display()
        ));
        return;
    }
    log_line(&format!(
        "INFO Assistant démarré : pid assistant {assistant_pid}, attente du pid parent {pid}, dépôt {}",
        repo.display()
    ));
    // Attente de la fin du processus Pandia (max ~60 s). Sans
    // fermeture, on n'essaie pas de remplacer l'exe, et on ne
    // relance pas un doublon.
    let mut closed = pid == assistant_pid;
    for _ in 0..600 {
        if closed || !process_alive(pid) {
            closed = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = std::fs::remove_file(&handshake);
    if !closed {
        log_line(&format!(
            "ÉCHEC Pandia (pid {pid}) toujours ouvert après 60 s : mise à jour abandonnée, rien touché."
        ));
        return;
    }
    log_line("INFO Pandia fermé, début du téléchargement.");

    let staging = staging_target_dir(repo);
    let staging_arg = staging.to_string_lossy().into_owned();
    let built = run_logged(
        repo,
        "git",
        &["pull", "--ff-only", "origin", "main"],
        "git pull",
    )
    .and_then(|_| {
        run_logged(
            &repo.join("rust"),
            "cargo",
            &["build", "--release", "--target-dir", &staging_arg],
            "cargo build --release (staging)",
        )
    });

    if let Err(e) = built {
        fail_and_relaunch_old(repo, &e);
        return;
    }
    log_line("INFO Compilation staging réussie, remplacement de l'exécutable.");
    let backup = match install_staged_exe(repo) {
        Ok(backup) => backup,
        Err(e) => {
            fail_and_relaunch_old(repo, &e);
            return;
        }
    };
    match relaunch_verified(repo, "nouvelle version") {
        Ok(new_pid) => log_line(&format!(
            "SUCCÈS Mise à jour terminée, nouvelle version relancée et vérifiée (pid {new_pid})."
        )),
        Err(e) => {
            // Nouvelle version morte dès la relance : remettre
            // l'ancienne en place avant de la relancer.
            if let Some(previous) = &backup {
                match restore_previous_exe(repo, previous) {
                    Ok(()) => log_line(
                        "INFO Ancien exécutable restauré après échec de relance.",
                    ),
                    Err(restore_error) => {
                        log_line(&format!("ÉCHEC {e} {restore_error}"));
                        return;
                    }
                }
            }
            fail_and_relaunch_old(repo, &e);
        }
    }
}
