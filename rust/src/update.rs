//! Mise à jour temporaire (développement) : bouton « Mettre à jour »
//! qui tire `main` depuis GitHub, recompile en release et relance
//! Pandia tout seul. À remplacer plus tard par une vraie mise à
//! jour par installateur téléchargé, pour les autres utilisateurs.
//!
//! Garde-fous : jamais d'écrasement de modifications locales,
//! jamais de `git clean`, jamais de `reset`. Si la compilation
//! échoue, l'ancienne version est relancée : l'utilisateur n'est
//! jamais bloqué sans lecteur.

use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const DETACHED_PROCESS: u32 = 0x0000_0008;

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

fn run(dir: &Path, prog: &str, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(prog);
    cmd.args(args).current_dir(dir);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    let out = cmd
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

/// Vérifie sans rien modifier. `Ok(true)` = mise à jour disponible.
/// Refuse si des modifications locales existent : on n'écrase
/// jamais le travail en cours.
pub fn update_available(repo: &Path) -> Result<bool, String> {
    if !run(repo, "git", &["status", "--porcelain"])?.is_empty() {
        return Err(
            "Modifications locales présentes : mise à jour annulée, rien n'a été touché."
                .into(),
        );
    }
    run(repo, "git", &["fetch", "origin", "main"])
        .map_err(|e| format!("Vérification GitHub impossible : {e}"))?;
    let local = run(repo, "git", &["rev-parse", "HEAD"])?;
    let remote = run(repo, "git", &["rev-parse", "origin/main"])?;
    Ok(local != remote)
}

/// Lance l'assistant de mise à jour : copie de l'exe courant dans
/// le dossier temporaire (Windows verrouille l'exe en cours, la
/// copie temporaire peut donc attendre, tirer, compiler et
/// relancer sans verrou), puis l'appelant ferme Pandia.
pub fn spawn_updater(repo: &Path) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let helper = std::env::temp_dir().join("pandia-updater.exe");
    std::fs::copy(&exe, &helper)
        .map_err(|e| format!("Assistant de mise à jour impossible à préparer : {e}"))?;
    let mut cmd = Command::new(&helper);
    cmd.arg("--self-update")
        .arg(std::process::id().to_string())
        .arg(repo);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    cmd.spawn()
        .map_err(|e| format!("Assistant de mise à jour impossible à lancer : {e}"))?;
    Ok(())
}

fn process_alive(pid: u32) -> bool {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("tasklist");
        cmd.args(["/FI", &format!("PID eq {pid}"), "/NH"]);
        cmd.creation_flags(CREATE_NO_WINDOW);
        match cmd.output() {
            Ok(out) => String::from_utf8_lossy(&out.stdout).contains(&pid.to_string()),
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

fn relaunch(repo: &Path) {
    let mut cmd = Command::new(app_exe(repo));
    cmd.current_dir(repo.join("rust"));
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
    let _ = cmd.spawn();
}

/// Mode assistant, exécuté par la copie temporaire : attend la
/// fermeture de Pandia, tire `main`, recompile, relance. En cas
/// d'échec, journalise l'erreur et relance l'ancienne version.
pub fn run_self_update(pid: u32, repo: &Path) {
    // Attente de la fin du processus Pandia (max ~30 s).
    for _ in 0..300 {
        if !process_alive(pid) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    let result = run(repo, "git", &["pull", "--ff-only", "origin", "main"])
        .and_then(|_| run(&repo.join("rust"), "cargo", &["build", "--release"]));

    if let Err(e) = result {
        let log = std::env::temp_dir().join("pandia-update.log");
        let _ = std::fs::write(
            &log,
            format!("Mise à jour Pandia échouée, ancienne version relancée.\n{e}\n"),
        );
    }
    // Succès : nouvel exe. Échec : ancien exe intact. Dans les
    // deux cas, Pandia repart tout seul.
    relaunch(repo);
}
