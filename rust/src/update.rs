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
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;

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

fn run(dir: &Path, prog: &str, args: &[&str]) -> Result<String, String> {
    let out = command(dir, prog, args)
        .output()
        .map_err(|e| format!("{prog} introuvable : {e}"))?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("{prog} a échoué (code {:?}).", out.status.code())
        } else {
            err
        })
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
    let out = command(dir, prog, args)
        .output()
        .map_err(|e| format!("{prog} introuvable : {e}"))?;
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
    let fetch = run(repo, "git", &["fetch", "origin", "main"]);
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

/// Nom d'assistant temporaire reconnu pour le nettoyage :
/// `pandia-updater-<pid>.exe`, pid uniquement numérique. Tout
/// autre fichier du dossier temporaire est intouchable.
pub fn is_stale_helper_name(name: &str, current_pid: u32) -> bool {
    let Some(pid) = name
        .strip_prefix("pandia-updater-")
        .and_then(|rest| rest.strip_suffix(".exe"))
    else {
        return false;
    };
    !pid.is_empty()
        && pid.bytes().all(|b| b.is_ascii_digit())
        && pid.parse::<u32>().map(|p| p != current_pid).unwrap_or(false)
}

/// Nettoie les assistants temporaires abandonnés (un par mise à
/// jour, jamais supprimés sinon). Sûr : uniquement le motif exact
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
        if !is_stale_helper_name(name, current_pid) {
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
            "INFO Nettoyage : {removed} ancien(s) assistant(s) temporaire(s) supprimé(s)."
        ));
    }
}

/// Lance l'assistant de mise à jour : copie de l'exe courant dans
/// le dossier temporaire (Windows verrouille l'exe en cours, la
/// copie temporaire peut donc attendre, tirer, compiler et
/// relancer sans verrou), puis l'appelant ferme Pandia. Nom
/// unique par processus : une copie précédente encore en cours
/// ne bloque pas la copie.
pub fn spawn_updater(repo: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let pid = std::process::id();
    cleanup_stale_helpers(pid);
    let helper = std::env::temp_dir().join(format!("pandia-updater-{pid}.exe"));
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
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    cmd.spawn().map_err(|e| {
        let message = format!("Assistant de mise à jour impossible à lancer : {e}");
        log_line(&format!("ÉCHEC {message}"));
        message
    })?;
    log_line("INFO Assistant lancé, Pandia va se fermer.");
    Ok(())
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
            Err(_) => false,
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

fn app_exe(repo: &Path) -> PathBuf {
    let name = if cfg!(windows) {
        "pandia-prototype.exe"
    } else {
        "pandia-prototype"
    };
    repo.join("rust/target/release").join(name)
}

fn relaunch(repo: &Path) -> Result<(), String> {
    let exe = app_exe(repo);
    if !exe.is_file() {
        return Err(format!("Exécutable introuvable : {}", exe.display()));
    }
    let mut cmd = Command::new(&exe);
    cmd.current_dir(repo.join("rust"));
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Relance impossible ({}) : {e}", exe.display()))
}

/// Mode assistant, exécuté par la copie temporaire : attend la
/// fermeture de Pandia, tire `main`, recompile, relance. En cas
/// d'échec, journalise l'erreur exacte et relance l'ancienne
/// version seulement dans ce cas ; au prochain lancement, le
/// bouton reproposera la recompilation grâce au hash compilé.
pub fn run_self_update(pid: u32, repo: &Path) {
    log_line(&format!(
        "INFO Assistant démarré : attente du pid {pid}, dépôt {}",
        repo.display()
    ));
    // Attente de la fin du processus Pandia (max ~60 s). Sans
    // fermeture, compiler échouerait sur l'exe verrouillé : on
    // n'essaie pas, et on ne relance pas un doublon.
    let mut closed = pid == std::process::id();
    for _ in 0..600 {
        if closed || !process_alive(pid) {
            closed = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if !closed {
        log_line(&format!(
            "ÉCHEC Pandia (pid {pid}) toujours ouvert après 60 s : mise à jour abandonnée, rien touché."
        ));
        return;
    }
    log_line("INFO Pandia fermé, début du téléchargement.");

    let result = run_logged(
        repo,
        "git",
        &["pull", "--ff-only", "origin", "main"],
        "git pull",
    )
    .and_then(|_| {
        run_logged(
            &repo.join("rust"),
            "cargo",
            &["build", "--release"],
            "cargo build --release",
        )
    });

    match result {
        Ok(_) => {
            log_line("INFO Compilation réussie, relance de la nouvelle version.");
            match relaunch(repo) {
                Ok(()) => log_line("SUCCÈS Mise à jour terminée, nouvelle version relancée."),
                Err(e) => log_line(&format!("ÉCHEC {e}")),
            }
        }
        Err(e) => {
            log_line(&format!(
                "ÉCHEC {e} Ancienne version relancée ; le bouton reproposera la recompilation."
            ));
            if let Err(relaunch_error) = relaunch(repo) {
                log_line(&format!("ÉCHEC {relaunch_error}"));
            }
        }
    }
}
