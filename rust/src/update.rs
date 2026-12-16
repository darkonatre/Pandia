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

use crate::process::{
    classify_candidate, current_identity, enumerate_candidates, identity_to_args,
    open_verified, pid_alive, same_exe_file, CandidateClass, HeldProcess, OpenError,
    ProcessIdentity,
};

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Drapeaux de création Windows d'un processus qui doit survivre à
/// son parent. Pas de `CREATE_NO_WINDOW` ici : Microsoft l'ignore
/// combiné à `DETACHED_PROCESS`, et l'exe release est en subsystem
/// graphique (`windows_subsystem`, voir main.rs), donc aucune
/// console n'est allouée quel que soit le lanceur (breakaway,
/// tâche planifiée, WMI). Les enfants console (git, cargo,
/// schtasks, powershell) reçoivent eux
/// `CREATE_NO_WINDOW` seul, voir `command`.
/// `DETACHED_PROCESS` seul ne suffit pas quand le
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

fn is_repo_root(dir: &Path) -> bool {
    dir.join(".git").exists() && dir.join("rust/Cargo.toml").exists()
}

/// Lit un fichier `repo-path.txt` : première ligne non vide,
/// guillemets et BOM tolérés (PowerShell 5.1 écrit en UTF-8 BOM).
/// Le chemin n'est accepté que s'il désigne un vrai dépôt Pandia.
fn repo_from_path_file(file: &Path) -> Option<PathBuf> {
    let content = std::fs::read_to_string(file).ok()?;
    let line = content
        .lines()
        .map(|line| line.trim().trim_start_matches('\u{feff}').trim())
        .find(|line| !line.is_empty())?;
    let repo = PathBuf::from(line.trim_matches('"'));
    is_repo_root(&repo).then_some(repo)
}

/// Emplacement AppData du pointeur dépôt : même dossier Pandia
/// que library.json sous Windows, config Pandia ailleurs.
fn appdata_repo_path_file() -> Option<PathBuf> {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        return Some(
            PathBuf::from(appdata)
                .join("Pandia")
                .join("repo-path.txt"),
        );
    }
    std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join(".config")
            .join("pandia")
            .join("repo-path.txt")
    })
}

/// Racine du dépôt pour un exécutable donné, dans l'ordre :
/// 1. `repo-path.txt` à côté de l'exe (installation réelle hors
///    dépôt, `%LOCALAPPDATA%\Programs\Pandia`) ;
/// 2. ancêtre du dépôt (développement, `cargo run`) ;
/// 3. `repo-path.txt` AppData (repli si le fichier voisin a été
///    perdu). Aucun chemin codé en dur.
pub fn repo_root_from_with_appdata(
    exe: &Path,
    appdata_file: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(dir) = exe.parent() {
        if let Some(repo) = repo_from_path_file(&dir.join("repo-path.txt")) {
            return Some(repo);
        }
    }
    if let Some(repo) = exe
        .ancestors()
        .skip(1)
        .find(|d| is_repo_root(d))
        .map(Path::to_path_buf)
    {
        return Some(repo);
    }
    appdata_file.and_then(repo_from_path_file)
}

pub fn repo_root() -> Option<PathBuf> {
    repo_root_from_with_appdata(
        &std::env::current_exe().ok()?,
        appdata_repo_path_file().as_deref(),
    )
}

/// Chemin absolu pour un argument d'assistant. En plus du sens
/// natif de la plateforme, reconnaître explicitement les formes
/// Windows `D:\…`, `D:/…` et UNC `\\serveur\partage\…` : les
/// tests tournent aussi hors Windows, et un chemin relatif au
/// lecteur (`D:dev\Pandia`) ou à la racine (`\dev\Pandia`) ne
/// doit jamais être accepté.
fn is_absolute_argument(path: &Path) -> bool {
    if path.is_absolute() {
        return true;
    }
    let text = path.to_string_lossy();
    let bytes = text.as_bytes();
    let drive_absolute = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    let unc_absolute = (text.starts_with(r"\\") || text.starts_with("//"))
        && text[2..]
            .chars()
            .next()
            .is_some_and(|c| c != '\\' && c != '/');
    drive_absolute || unc_absolute
}

/// Arguments du mode assistant :
/// `--self-update <pid> <repo> [exe à remplacer et relancer]`.
/// La cible est l'exécutable réellement lancé (installation hors
/// dépôt comprise) ; absente, ancien comportement dépôt. Dépôt
/// et cible doivent être absolus : l'assistant tourne depuis un
/// dossier temporaire, un chemin relatif y désignerait autre
/// chose et pourrait remplacer le mauvais exécutable.
pub fn parse_self_update(args: &[String]) -> Option<(u32, PathBuf, Option<PathBuf>)> {
    let i = args.iter().position(|a| a == "--self-update")?;
    let pid: u32 = args.get(i + 1)?.parse().ok()?;
    let repo = PathBuf::from(args.get(i + 2)?);
    if !is_absolute_argument(&repo) {
        return None;
    }
    let target = match args.get(i + 3) {
        Some(target) => {
            let target = PathBuf::from(target);
            if !is_absolute_argument(&target) {
                return None;
            }
            Some(target)
        }
        None => None,
    };
    Some((pid, repo, target))
}

// --- Écran de chargement de la mise à jour (0.4.6) ---
//
// Progression réelle et monotone, jamais de recul : chaque étape
// du protocole a un pourcentage cible, l'affichage lisse vers la
// cible sans jamais la dépasser ni redescendre. Le parent affiche
// l'overlay dès le clic (5 %), l'assistant prend le relais à 15 %
// dans sa propre fenêtre, ouverte avant le handshake. 100 %
// seulement après la preuve prête + 2 s de survie (voir
// `relaunch_verified`). En cas d'échec, le pourcentage se gèle et
// le texte annonce la restauration : jamais de barre qui recule
// ni de faux 100 %.

pub const PROGRESS_CLICK: f32 = 5.0;
pub const PROGRESS_DECISION: f32 = 10.0;
pub const PROGRESS_ASSISTANT: f32 = 15.0;
pub const PROGRESS_PARENT_CLOSED: f32 = 20.0;
pub const PROGRESS_PULL_START: f32 = 25.0;
pub const PROGRESS_PULL_DONE: f32 = 35.0;
/// Plafond de l'asymptote de compilation : la barre avance
/// toujours, de plus en plus doucement, sans jamais promettre
/// la fin avant qu'elle soit réelle.
pub const PROGRESS_BUILD_CAP: f32 = 75.0;
pub const PROGRESS_BUILD_DONE: f32 = 80.0;
pub const PROGRESS_INSTALL_START: f32 = 85.0;
pub const PROGRESS_INSTALL_DONE: f32 = 90.0;
pub const PROGRESS_RELAUNCH: f32 = 92.0;
pub const PROGRESS_SURVIVAL: f32 = 95.0;
pub const PROGRESS_PROOF: f32 = 98.0;
pub const PROGRESS_DONE: f32 = 100.0;

/// Un événement de progression émis par le protocole de mise à
/// jour vers l'écran de chargement (overlay parent ou fenêtre
/// assistant). `building` signale la compilation : la cible est
/// alors calculée par l'interface selon le temps écoulé
/// (`build_progress`). `frozen` gèle l'affichage (rollback).
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateProgress {
    pub target: f32,
    pub phase: String,
    pub building: bool,
    pub frozen: bool,
}

impl UpdateProgress {
    pub fn new(target: f32, phase: &str) -> Self {
        Self {
            target,
            phase: phase.to_string(),
            building: false,
            frozen: false,
        }
    }

    pub fn building(target: f32, phase: &str) -> Self {
        Self {
            building: true,
            ..Self::new(target, phase)
        }
    }

    pub fn frozen(phase: &str) -> Self {
        Self {
            frozen: true,
            ..Self::new(0.0, phase)
        }
    }
}

/// Callback de progression, appelé depuis le thread de travail
/// (vérification parent ou assistant). L'interface le reçoit via
/// un état partagé et lisse l'affichage sur son timer 16 ms.
pub type ProgressCallback = std::sync::Arc<dyn Fn(UpdateProgress) + Send + Sync>;

pub fn no_progress() -> ProgressCallback {
    std::sync::Arc::new(|_| {})
}

fn emit(progress: &ProgressCallback, target: f32, phase: &str) {
    progress(UpdateProgress::new(target, phase));
}

/// Cible pendant la compilation : asymptote douce de 35 % vers
/// le plafond 75 %, constante de temps ~45 s. À 45 s on est vers
/// 60 %, à 2 min vers 72 % ; la fin réelle de la compilation
/// pose ensuite 80 %. Fonction pure, monotone, toujours < 75.
pub fn build_progress(elapsed_secs: f64) -> f32 {
    let t = elapsed_secs.max(0.0);
    let start = PROGRESS_PULL_DONE as f64;
    let cap = PROGRESS_BUILD_CAP as f64;
    let value = start + (cap - start) * (1.0 - (-t / 45.0).exp());
    (value as f32).min(PROGRESS_BUILD_CAP - 0.1)
}

/// Lissage d'affichage : exponentiel (τ = 375 ms), dt borné pour
/// qu'un hoquet de l'interface ne fasse pas sauter la barre,
/// vitesse maximale pour les grands écarts, jamais de recul,
/// jamais de dépassement de la cible. Le pourcentage affiché est
/// le plancher de la valeur lissée : on ne promet jamais un
/// pour-cent pas encore atteint. Seul accroc assumé : à cible
/// 100, on accroche exactement 100 dès 99,5 (l'asymptote du
/// lissage n'y arriverait jamais, et 100 n'est émis qu'après la
/// preuve + 2 s).
pub struct ProgressTracker {
    displayed: f32,
    target: f32,
    frozen: bool,
}

const SMOOTH_TAU_SECS: f32 = 0.375;
const MAX_SPEED_PER_SEC: f32 = 60.0;
const MAX_DT_SECS: f32 = 0.05;

impl ProgressTracker {
    pub fn new(start: f32) -> Self {
        let start = start.clamp(0.0, PROGRESS_DONE);
        Self {
            displayed: start,
            target: start,
            frozen: false,
        }
    }

    /// Nouvelle cible : monotone, une cible plus basse que
    /// l'actuelle est ignorée, et tout est ignoré une fois gelé.
    pub fn set_target(&mut self, target: f32) {
        if self.frozen {
            return;
        }
        self.target = self.target.max(target.clamp(0.0, PROGRESS_DONE));
    }

    /// Gel rollback : l'affichage s'arrête là où il est, le texte
    /// de phase seul continue de changer.
    pub fn freeze(&mut self) {
        self.frozen = true;
        self.target = self.displayed;
    }

    pub fn is_frozen(&self) -> bool {
        self.frozen
    }

    pub fn displayed(&self) -> f32 {
        self.displayed
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn percent(&self) -> i32 {
        (self.displayed.floor() as i32).clamp(0, 100)
    }

    /// Avance l'affichage de `dt_secs` (timer 16 ms côté
    /// interface) et renvoie la nouvelle valeur affichée.
    pub fn advance(&mut self, dt_secs: f32) -> f32 {
        if self.frozen || self.displayed >= self.target {
            return self.displayed;
        }
        let dt = dt_secs.clamp(0.0, MAX_DT_SECS);
        if dt <= 0.0 {
            return self.displayed;
        }
        let alpha = 1.0 - (-dt / SMOOTH_TAU_SECS).exp();
        let step = ((self.target - self.displayed) * alpha).min(MAX_SPEED_PER_SEC * dt);
        self.displayed += step;
        if self.target >= PROGRESS_DONE && self.displayed >= 99.5 {
            self.displayed = PROGRESS_DONE;
        } else if self.target - self.displayed < 0.01 {
            self.displayed = self.target;
        }
        self.displayed
    }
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
        "schtasks" => {
            if let Some(p) = env_path("SystemRoot", &format!(r"System32\{prog}.exe")) {
                out.push(p);
            }
        }
        "powershell" => {
            if let Some(p) = env_path(
                "SystemRoot",
                r"System32\WindowsPowerShell\v1.0\powershell.exe",
            ) {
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
    // Aucune entrée interactive : git/cargo ne doivent jamais
    // attendre une réponse dans une console invisible. Explicite
    // car le parent release (subsystem graphique) n'a pas de
    // handles console à hériter.
    cmd.stdin(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn command_failure(prog: &str, args: &[&str], status: std::process::ExitStatus, stderr: &str) -> String {
    let err = stderr.trim().to_string();
    let detail = if err.is_empty() {
        format!("{prog} a échoué (code {:?}).", status.code())
    } else {
        err
    };
    log_line(&format!(
        "INFO Échec commande {prog} {} : {detail}",
        args.join(" ")
    ));
    detail
}

/// Exécute une commande externe **toujours bornée** (0.4.7) :
/// aucune commande critique de la mise à jour ne peut attendre
/// indéfiniment (réseau muet, demande d'identifiants, outil
/// coincé). Sorties lues par threads dédiés pour ne pas
/// bloquer sur un tube plein (cargo écrit beaucoup), entrée
/// coupée, `GIT_TERMINAL_PROMPT=0`, aucune console. Au-delà du
/// délai, l'enfant direct est arrêté par son handle et attendu.
/// Limite assumée : les petits-enfants d'un outil tué (rustc
/// sous cargo) peuvent survivre un moment dans le staging,
/// jamais dans le dossier installé.
fn run_bounded(
    dir: &Path,
    prog: &str,
    args: &[&str],
    timeout: std::time::Duration,
    label: Option<&str>,
) -> Result<String, String> {
    if let Some(label) = label {
        log_line(&format!(
            "INFO {label} : {} {} (dossier {}, borne {} s)",
            resolve_program(prog).display(),
            args.join(" "),
            dir.display(),
            timeout.as_secs()
        ));
    }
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
    let read_pipe = |pipe: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(mut pipe) = pipe {
                use std::io::Read as _;
                let _ = pipe.read_to_string(&mut text);
            }
            text
        })
    };
    let stdout_reader = read_pipe(
        child
            .stdout
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn std::io::Read + Send>),
    );
    let stderr_reader = read_pipe(
        child
            .stderr
            .take()
            .map(|pipe| Box::new(pipe) as Box<dyn std::io::Read + Send>),
    );
    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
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
    };
    let stdout = stdout_reader.join().unwrap_or_default();
    let stderr = stderr_reader.join().unwrap_or_default();
    let stdout = stdout.trim().to_string();
    let stderr = stderr.trim().to_string();
    if let Some(label) = label {
        if !stdout.is_empty() {
            log_line(&format!("INFO {label} sortie : {stdout}"));
        }
        if !stderr.is_empty() {
            log_line(&format!("INFO {label} stderr : {stderr}"));
        }
        if status.success() {
            log_line(&format!("INFO {label} terminé avec succès."));
            return Ok(stdout);
        }
        let detail = if stderr.is_empty() { stdout } else { stderr };
        return Err(if detail.is_empty() {
            format!("{label} a échoué (code {:?}).", status.code())
        } else {
            format!("{label} a échoué : {detail}")
        });
    }
    if status.success() {
        Ok(stdout)
    } else {
        Err(command_failure(prog, args, status, &stderr))
    }
}

/// Commande courte bornée à 30 s (git status/rev-parse,
/// schtasks) : assez pour un HDD lent, jamais un blocage.
fn run(dir: &Path, prog: &str, args: &[&str]) -> Result<String, String> {
    run_bounded(dir, prog, args, std::time::Duration::from_secs(30), None)
}

fn run_with_timeout(
    dir: &Path,
    prog: &str,
    args: &[&str],
    timeout: std::time::Duration,
) -> Result<String, String> {
    run_bounded(dir, prog, args, timeout, None)
}

/// Comme `run`, mais journalise début, sortie complète et erreur
/// exacte, avec une borne explicite par appelant (tirage,
/// compilation) : c'est ce qui manquait pour comprendre un
/// échec chez l'utilisateur sans lui demander de manipulations.
fn run_logged(
    dir: &Path,
    prog: &str,
    args: &[&str],
    label: &str,
    timeout: std::time::Duration,
) -> Result<String, String> {
    run_bounded(dir, prog, args, timeout, Some(label))
}

/// Vérifie sans rien modifier, en comparant exe compilé, code
/// local et GitHub. Refuse si des modifications locales existent :
/// on n'écrase jamais le travail en cours. Sans réseau, si le
/// code local est déjà plus récent que l'exe, la recompilation
/// reste proposée : réparer ne doit pas dépendre de GitHub.
/// État initial du bouton, sans réseau : si l'exe compilé, le
/// code local et le dernier `origin/main` connu sont alignés, le
/// bouton dit « À jour » dès l'ouverture (défaut vu le 16 déc :
/// « Mettre à jour • 0.5.8 » alors que la 0.5.8 tournait).
/// Sinon état neutre : le clic vérifiera vraiment sur GitHub.
pub fn initial_update_state(repo: &Path, compiled_hash: &str) -> &'static str {
    let local = run(repo, "git", &["rev-parse", "HEAD"]);
    let remote = run(repo, "git", &["rev-parse", "origin/main"]);
    match (local, remote) {
        (Ok(local), Ok(remote))
            if decide(compiled_hash, &local, &remote) == UpdateDecision::UpToDate =>
        {
            "uptodate"
        }
        _ => "idle",
    }
}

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

/// Échappement d'un argument selon les règles Windows
/// (`CommandLineToArgvW`) : guillemets seulement si nécessaire,
/// antislashs doublés devant un guillemet ou en fin d'argument
/// quoté. Fonction pure, testée : les chemins avec espaces,
/// guillemets ou antislash final ne peuvent pas casser la ligne
/// de commande ni injecter un argument supplémentaire.
pub fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.bytes().any(|b| matches!(b, b' ' | b'\t' | b'\n' | b'"')) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                backslashes = 0;
                out.push(c);
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

/// Ligne de commande Windows complète : programme toujours quoté
/// (chemin absolu vérifié par l'appelant), arguments échappés.
pub fn windows_command_line(program: &Path, args: &[String]) -> String {
    let mut line = quote_windows_arg(&program.to_string_lossy());
    for arg in args {
        line.push(' ');
        line.push_str(&quote_windows_arg(arg));
    }
    line
}

/// Chaîne PowerShell entre apostrophes : la seule échappatoire
/// est l'apostrophe doublée, aucun `$`, backtick ou guillemet ne
/// peut sortir de la chaîne. Fonction pure, testée.
pub fn powershell_single_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

/// Script PowerShell de création WMI : `Win32_Process.Create`
/// lance le processus depuis le service WMI, donc hors du Job
/// Object de `cargo run` qui tue l'assistant au repli sans
/// breakaway (journal réel : breakaway refusé, os error 5).
/// Chemins absolus, dossier courant explicite, `ReturnValue` et
/// `ProcessId` imprimés pour le journal.
pub fn wmi_create_script(command_line: &str, current_dir: &Path) -> String {
    format!(
        "$ErrorActionPreference='Stop'; \
         $r=Invoke-CimMethod -ClassName Win32_Process -MethodName Create \
         -Arguments @{{CommandLine={};CurrentDirectory={}}}; \
         Write-Output ('PANDIA_WMI_RETURN=' + $r.ReturnValue); \
         Write-Output ('PANDIA_WMI_PID=' + $r.ProcessId); \
         if ($r.ReturnValue -ne 0) {{ exit 1 }}",
        powershell_single_quote(command_line),
        powershell_single_quote(&current_dir.to_string_lossy()),
    )
}

/// Base64 standard, maison : aucune dépendance pour encoder le
/// script PowerShell en `-EncodedCommand` (UTF-16LE), ce qui
/// supprime tout problème d'échappement de la ligne de commande
/// de powershell.exe elle-même.
pub fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

pub fn powershell_encoded_command(script: &str) -> String {
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    base64_encode(&utf16)
}

/// Lit `PANDIA_WMI_RETURN` / `PANDIA_WMI_PID` imprimés par le
/// script. Fonction pure, testée.
pub fn parse_wmi_output(output: &str) -> Option<(u32, u32)> {
    let mut ret = None;
    let mut pid = None;
    for line in output.lines() {
        if let Some(v) = line.trim().strip_prefix("PANDIA_WMI_RETURN=") {
            ret = v.trim().parse().ok();
        }
        if let Some(v) = line.trim().strip_prefix("PANDIA_WMI_PID=") {
            pid = v.trim().parse().ok();
        }
    }
    Some((ret?, pid?))
}

/// Nom de tâche planifiée unique et sûr (aucun caractère spécial
/// venu d'un chemin) : pid du lanceur + horodatage.
pub fn scheduled_task_name(pid: u32, secs: u64) -> String {
    format!("PandiaUpdate-{pid}-{secs}")
}

struct SpawnedOutside {
    pid: Option<u32>,
    child: Option<Child>,
    task_name: Option<String>,
    method: &'static str,
}

fn spawn_direct(
    program: &Path,
    args: &[String],
    workdir: &Path,
    breakaway: bool,
    label: &str,
) -> Result<Child, String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(workdir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(detached_creation_flags(breakaway));
    #[cfg(not(windows))]
    let _ = breakaway;
    cmd.spawn().map_err(|e| format!("{label} lancement direct impossible : {e}"))
}

#[cfg(windows)]
fn spawn_via_wmi(
    program: &Path,
    args: &[String],
    workdir: &Path,
    label: &str,
) -> Result<u32, String> {
    let script = wmi_create_script(&windows_command_line(program, args), workdir);
    let encoded = powershell_encoded_command(&script);
    let out = run_with_timeout(
        workdir,
        "powershell",
        &[
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &encoded,
        ],
        std::time::Duration::from_secs(20),
    )
    .map_err(|e| format!("{label} WMI impossible : {e}"))?;
    match parse_wmi_output(&out) {
        Some((0, pid)) if pid > 0 => {
            log_line(&format!(
                "INFO {label} lancé via WMI Win32_Process.Create : ReturnValue 0, pid {pid}, dossier {}.",
                workdir.display()
            ));
            Ok(pid)
        }
        Some((ret, pid)) => Err(format!(
            "{label} WMI refusé : ReturnValue {ret}, ProcessId {pid}."
        )),
        None => Err(format!("{label} WMI sans réponse lisible : {out}")),
    }
}

#[cfg(windows)]
fn spawn_via_schtasks(
    program: &Path,
    args: &[String],
    workdir: &Path,
    label: &str,
) -> Result<String, String> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let name = scheduled_task_name(std::process::id(), secs);
    // /TR reçoit la ligne de commande entière ; schtasks exige
    // les guillemets du programme échappés dans son argument.
    // /IT : tâche interactive, fenêtre visible dans la session
    // de l'utilisateur (indispensable pour la relance, WMI
    // lancerait en session 0 invisible). /RL LIMITED : aucun
    // droit administrateur. Horaire passé : /Run déclenche quand
    // même, la tâche est supprimée après handshake/vérification.
    let task_run = windows_command_line(program, args);
    run(
        workdir,
        "schtasks",
        &[
            "/Create", "/TN", &name, "/TR", &task_run, "/SC", "ONCE", "/ST", "00:00",
            "/IT", "/RL", "LIMITED", "/F",
        ],
    )
    .map_err(|e| format!("{label} schtasks création impossible : {e}"))?;
    if let Err(e) = run(workdir, "schtasks", &["/Run", "/TN", &name]) {
        let _ = run(workdir, "schtasks", &["/Delete", "/TN", &name, "/F"]);
        return Err(format!("{label} schtasks lancement impossible : {e}"));
    }
    log_line(&format!(
        "INFO {label} lancé via tâche planifiée interactive {name} (hors Job Object)."
    ));
    Ok(name)
}

fn delete_scheduled_task(name: &str, workdir: &Path) {
    match run(workdir, "schtasks", &["/Delete", "/TN", name, "/F"]) {
        Ok(_) => log_line(&format!("INFO Tâche planifiée {name} supprimée.")),
        Err(e) => log_line(&format!(
            "INFO Tâche planifiée {name} non supprimée (sans gravité, nom unique) : {e}"
        )),
    }
}

/// Lance un processus qui doit survivre à Pandia, hors du Job
/// Object de `cargo run` : d'abord le breakaway direct ; refusé
/// (journal réel : os error 5, job sans droit de sortie), on
/// passe par un lanceur système qui n'hérite pas du job —
/// WMI `Win32_Process.Create` pour l'assistant (sans fenêtre),
/// tâche planifiée interactive pour la relance (fenêtre visible
/// dans la session), chacun en repli de l'autre quand c'est sûr.
/// Aucun repli direct sans breakaway : refus propre plutôt
/// qu'un assistant tué par le Job après fermeture du parent.
/// Sécurité : programme et dossier absolus exigés, arguments
/// échappés Windows, script PowerShell encodé, aucune injection
/// possible depuis un nom de chemin.
fn spawn_outside_job(
    program: &Path,
    args: &[String],
    workdir: &Path,
    label: &str,
    visible: bool,
) -> Result<SpawnedOutside, String> {
    if !program.is_absolute() || !workdir.is_absolute() {
        return Err(format!(
            "{label} chemins non absolus refusés : {} / {}",
            program.display(),
            workdir.display()
        ));
    }
    if !program.is_file() {
        return Err(format!("{label} exécutable introuvable : {}", program.display()));
    }
    match spawn_direct(program, args, workdir, true, label) {
        Ok(child) => {
            log_line(&format!(
                "INFO {label} lancé détaché : pid {}, sortie du Job Object acceptée.",
                child.id()
            ));
            return Ok(SpawnedOutside {
                pid: Some(child.id()),
                child: Some(child),
                task_name: None,
                method: "breakaway",
            });
        }
        Err(e) => log_line(&format!(
            "INFO {label} : breakaway refusé ({e}), lancement hors Job Object via le système."
        )),
    }
    #[cfg(not(windows))]
    let _ = visible;
    #[cfg(windows)]
    {
        if visible {
            // Relance : schtasks interactif d'abord (visible).
            // WMI écarté ici : processus en session 0, fenêtre
            // invisible, fausse réussite.
            match spawn_via_schtasks(program, args, workdir, label) {
                Ok(name) => {
                    return Ok(SpawnedOutside {
                        pid: None,
                        child: None,
                        task_name: Some(name),
                        method: "schtasks",
                    })
                }
                Err(e) => log_line(&format!("INFO {e}")),
            }
        } else {
            // Tâche planifiée interactive d'abord (session
            // utilisateur, environnement cohérent), WMI en
            // dernier recours (session 0, environnement divergent).
            match spawn_via_schtasks(program, args, workdir, label) {
                Ok(name) => {
                    return Ok(SpawnedOutside {
                        pid: None,
                        child: None,
                        task_name: Some(name),
                        method: "schtasks",
                    })
                }
                Err(e) => {
                    log_line(&format!("INFO {e} Repli WMI."));
                    match spawn_via_wmi(program, args, workdir, label) {
                        Ok(pid) => {
                            return Ok(SpawnedOutside {
                                pid: Some(pid),
                                child: None,
                                task_name: None,
                                method: "WMI",
                            })
                        }
                        Err(e2) => log_line(&format!("INFO {e2}")),
                    }
                }
            }
        }
    }
    // Aucun repli direct sans breakaway : lancé dans le Job
    // Object de cargo run, l'assistant mourrait à la fermeture
    // du parent après un handshake trompeur (cause n°1 des
    // échecs passés, audit 0.4.3). Refus propre : l'appelant
    // garde Pandia ouvert et explique.
    Err(format!(
        "{label} : échappement du Job Object impossible (breakaway, tâche planifiée et WMI en échec), mise à jour refusée plutôt que risquer une fermeture sans relance."
    ))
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
    let lock = acquire_update_lock()?;
    match spawn_updater_locked(repo) {
        Ok(pid) => Ok(pid),
        Err(e) => {
            let _ = std::fs::remove_file(&lock);
            Err(e)
        }
    }
}

fn spawn_updater_locked(repo: &Path) -> Result<u32, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let pid = std::process::id();
    cleanup_stale_helpers(pid);
    let helper = std::env::temp_dir().join(format!("pandia-updater-{pid}.exe"));
    let handshake = handshake_path(pid);
    // Un handshake d'une tentative précédente ne prouve rien.
    let _ = std::fs::remove_file(&handshake);
    let target_abs = absolute(&exe);
    log_line(&format!(
        "INFO Début mise à jour : exe lancé {}, assistant {}, pid {pid}, dépôt {}",
        target_abs.display(),
        helper.display(),
        repo.display()
    ));
    std::fs::copy(&exe, &helper).map_err(|e| {
        let message = format!("Assistant de mise à jour impossible à préparer : {e}");
        log_line(&format!("ÉCHEC {message}"));
        message
    })?;
    let repo_abs = absolute(repo);
    let helper_abs = absolute(&helper);
    // Identité complète du parent transmise à l'assistant
    // (0.4.7) : PID + création FILETIME + exe + SID + session.
    // Un assistant ancien ignore ces arguments supplémentaires ;
    // un assistant 0.4.7 ouvre le handle du parent avant le
    // handshake et exige la concordance en faisceau complet.
    let mut assistant_args = vec![
        "--self-update".to_string(),
        pid.to_string(),
        repo_abs.to_string_lossy().into_owned(),
        // Cible à remplacer/relancer : l'exe réellement lancé,
        // installé hors dépôt ou dans target/release.
        target_abs.to_string_lossy().into_owned(),
    ];
    match current_identity() {
        Some(identity) => {
            log_line(&format!(
                "INFO Identité parent transmise : pid {}, création {}, session {}, exe {}.",
                identity.pid, identity.creation_filetime, identity.session_id, identity.exe_path
            ));
            assistant_args.extend(identity_to_args(&identity));
        }
        None => log_line(
            "INFO Identité parent illisible avant lancement : l'assistant la relira sur le handle ouvert avant le handshake.",
        ),
    }
    let mut spawned = spawn_outside_job(
        &helper_abs,
        &assistant_args,
        &repo_abs,
        "Assistant de mise à jour",
        false,
    )
    .map_err(|e| {
        log_line(&format!("ÉCHEC {e}"));
        e
    })?;
    // Handshake : attendre que l'assistant écrive son PID avant de
    // fermer Pandia. Assistant mort ou muet après 15 s : on arrête
    // tout, Pandia reste ouvert, l'utilisateur peut réessayer.
    // Le PID attendu est celui du lancement direct/WMI ; via
    // tâche planifiée il n'est connu que par le handshake.
    let mut handshake_mismatch_logged = false;
    for _ in 0..150 {
        if let Ok(content) = std::fs::read_to_string(&handshake) {
            if let Some(assistant_pid) = parse_handshake(&content) {
                // Le PID du handshake ne suffit pas : l'assistant
                // doit être la copie temporaire lancée, même
                // utilisateur et même session (0.4.7). Un PID
                // réutilisé ou un fichier périmé ne déclenche
                // jamais la fermeture du lecteur.
                let identity_ok = assistant_identity_ok(assistant_pid, &helper_abs);
                if !identity_ok && !handshake_mismatch_logged {
                    handshake_mismatch_logged = true;
                    log_line(&format!(
                        "INFO Handshake ignoré : pid {assistant_pid} n'est pas l'assistant attendu {} (identité invérifiable ou divergente).",
                        helper_abs.display()
                    ));
                }
                if identity_ok
                    && (spawned.pid.is_none() || spawned.pid == Some(assistant_pid))
                {
                    log_line(&format!(
                        "INFO Handshake assistant reçu : pid {assistant_pid} vivant (lancement {}), Pandia va se fermer.",
                        spawned.method
                    ));
                    if let Some(name) = &spawned.task_name {
                        delete_scheduled_task(name, &repo_abs);
                    }
                    return Ok(assistant_pid);
                }
            }
        }
        if let Some(child) = &mut spawned.child {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let message = format!(
                        "Assistant de mise à jour mort dès le démarrage (statut {status})."
                    );
                    log_line(&format!("ÉCHEC {message}"));
                    return Err(message);
                }
                Ok(None) => {}
                Err(e) => {
                    let message = format!("Assistant de mise à jour invérifiable : {e}");
                    log_line(&format!("ÉCHEC {message}"));
                    return Err(message);
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if let Some(child) = &mut spawned.child {
        let _ = child.kill();
    }
    if let Some(name) = &spawned.task_name {
        delete_scheduled_task(name, &repo_abs);
    }
    let message =
        "Assistant de mise à jour sans handshake après 15 s : mise à jour annulée, Pandia reste ouvert."
            .to_string();
    log_line(&format!("ÉCHEC {message}"));
    Err(message)
}

/// Vrai si ce PID tourne encore. Réservé aux preuves déjà
/// authentifiées par ailleurs (nonce de preuve prête, handle
/// enfant) : jamais pour décider de tuer, l'identité par
/// handle (`crate::process`) décide de cela.
fn process_alive(pid: u32) -> bool {
    pid_alive(pid)
}

/// L'assistant du handshake est-il bien la copie temporaire
/// lancée, même utilisateur, même session ? Hors Windows, le
/// PID du fichier suffit (développement seulement).
fn assistant_identity_ok(assistant_pid: u32, helper: &Path) -> bool {
    #[cfg(windows)]
    {
        let Some(own) = current_identity() else {
            return false;
        };
        match open_verified(assistant_pid, None, false) {
            Ok(held) => {
                let identity = held.identity();
                same_exe_file(
                    &identity.exe_path,
                    identity.exe_file,
                    &helper.to_string_lossy(),
                    None,
                ) && classify_candidate(identity, &own.sid, own.session_id)
                    == CandidateClass::SameUserSession
            }
            Err(_) => false,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = helper;
        assistant_pid > 0
    }
}

/// Décision d'attente du parent, fonction pure et testée.
/// Le parent a son propre watchdog (sortie forcée par
/// `TerminateProcess` sur soi après sauvegarde, voir main.rs)
/// et la reprise est sauvegardée avant le lancement. Grâce
/// courte de 6 s après le handshake ; toujours vivant ensuite,
/// l'assistant termine **le handle tenu**, identité revérifiée
/// sur ce handle, attente bornée de 5 s. Abandon à 15 s dans
/// tous les cas : fini l'attente de 60 s devant un zombie, et
/// jamais de tir sur un PID réutilisé (l'identité divergente
/// est détectée à l'ouverture du handle, avant le handshake).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParentCloseAction {
    Wait,
    KillParent,
    Closed,
    Abandon,
}

pub const PARENT_CLOSE_GRACE_SECS: f64 = 6.0;
pub const PARENT_CLOSE_DEADLINE_SECS: f64 = 15.0;

pub fn parent_close_action(
    elapsed_secs: f64,
    alive: bool,
    kill_attempted: bool,
) -> ParentCloseAction {
    if !alive {
        return ParentCloseAction::Closed;
    }
    if elapsed_secs >= PARENT_CLOSE_DEADLINE_SECS {
        return ParentCloseAction::Abandon;
    }
    if !kill_attempted && elapsed_secs >= PARENT_CLOSE_GRACE_SECS {
        return ParentCloseAction::KillParent;
    }
    ParentCloseAction::Wait
}

/// Handle du parent ouvert **avant le handshake** : c'est lui,
/// et lui seul, qui pourra être terminé après la grâce.
/// `AlreadyGone` : identité divergente à l'ouverture, le parent
/// visé est déjà parti (PID réutilisé par autre chose, jamais
/// tué). `Unverifiable` : ouverture refusée, on attendra sans
/// jamais tirer, abandon borné.
enum ParentHandle {
    Held(HeldProcess),
    AlreadyGone,
    Unverifiable,
}

fn open_parent_handle(
    pid: u32,
    expected: Option<&ProcessIdentity>,
    target: &Path,
) -> ParentHandle {
    match open_verified(pid, expected, true) {
        Ok(held) => {
            // Parent ancien sans identité transmise : l'identité
            // relue sur le handle doit au moins prouver le même
            // fichier exe que la cible, même utilisateur, même
            // session. Sinon le PID a été réutilisé par autre
            // chose : parent déjà parti, jamais tué.
            if expected.is_none() {
                let identity = held.identity().clone();
                let own = current_identity();
                let ok = same_exe_file(
                    &identity.exe_path,
                    identity.exe_file,
                    &target.to_string_lossy(),
                    None,
                ) && own.as_ref().is_some_and(|own| {
                    classify_candidate(&identity, &own.sid, own.session_id)
                        == CandidateClass::SameUserSession
                });
                if !ok {
                    log_line(&format!(
                        "INFO Parent pid {pid} sans identité transmise et identité relue divergente ({}, session {}) : parent considéré déjà parti, jamais tué.",
                        identity.exe_path, identity.session_id
                    ));
                    return ParentHandle::AlreadyGone;
                }
            }
            let identity = held.identity();
            log_line(&format!(
                "INFO Handle parent tenu avant handshake : pid {}, création {}, session {}, exe {}.",
                identity.pid, identity.creation_filetime, identity.session_id, identity.exe_path
            ));
            ParentHandle::Held(held)
        }
        Err(OpenError::IdentityMismatch(observed)) => {
            log_line(&format!(
                "INFO Parent pid {pid} déjà parti : le PID désigne maintenant {} (création {}, session {}), jamais tué.",
                observed.exe_path, observed.creation_filetime, observed.session_id
            ));
            ParentHandle::AlreadyGone
        }
        Err(OpenError::Unverifiable(reason)) => {
            log_line(&format!(
                "INFO Parent pid {pid} invérifiable ({reason}) : attente sans fermeture forcée, abandon borné."
            ));
            ParentHandle::Unverifiable
        }
    }
}

/// Attend la fermeture du parent après le handshake, sur le
/// handle tenu. Vrai si le parent est parti.
fn wait_parent_closed(pid: u32, parent: &ParentHandle) -> bool {
    match parent {
        ParentHandle::AlreadyGone => true,
        ParentHandle::Held(held) => {
            let start = std::time::Instant::now();
            let mut kill_attempted = false;
            loop {
                let elapsed = start.elapsed().as_secs_f64();
                match parent_close_action(elapsed, held.is_alive(), kill_attempted) {
                    ParentCloseAction::Closed => return true,
                    ParentCloseAction::Abandon => return false,
                    ParentCloseAction::KillParent => {
                        kill_attempted = true;
                        log_line(&format!(
                            "INFO Parent pid {pid} toujours ouvert {PARENT_CLOSE_GRACE_SECS:.0} s après le handshake malgré son watchdog : fermeture forcée sur le handle tenu, identité revérifiée (reprise déjà sauvegardée)."
                        ));
                        if held.terminate_and_wait(std::time::Duration::from_secs(5)) {
                            log_line(&format!(
                                "INFO Parent pid {pid} fermé de force, sortie vérifiée sur le handle."
                            ));
                            return true;
                        }
                        log_line(&format!(
                            "INFO Parent pid {pid} toujours présent après fermeture forcée vérifiée : abandon borné, rien touché."
                        ));
                    }
                    ParentCloseAction::Wait => {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                }
            }
        }
        ParentHandle::Unverifiable => {
            // Aucun handle, aucune identité : on observe le PID
            // sans jamais tirer. Réutilisé par un autre
            // programme, il fera abandonner à 15 s plutôt que
            // risquer un remplacement sous un lecteur vivant.
            let start = std::time::Instant::now();
            loop {
                if !process_alive(pid) {
                    return true;
                }
                if start.elapsed().as_secs_f64() >= PARENT_CLOSE_DEADLINE_SECS {
                    return false;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }
}

/// Ferme les autres instances qui tiennent le même fichier exe
/// que la cible ou une DLL Pandia, avant le tirage, avant le
/// remplacement et avant toute relance (0.4.7). Même SID, même
/// session : fermeture douce `WM_CLOSE`, grâce 3 s, puis forcée
/// vérifiée sur handle, sortie prouvée. Autre utilisateur ou
/// autre session : jamais tué ; avant tirage/remplacement,
/// bloqueur qui fait avorter proprement ; avant relance de
/// l'ancienne version dans notre session, il est seulement
/// journalisé (cette instance préexistait, la restaurer dans
/// notre session n'est pas un doublon). Invérifiable : bloqueur
/// dans tous les cas. Ré-énumération de contrôle après
/// fermeture, bornée à 3 passages.
fn close_other_instances(
    repo: &Path,
    target: &Path,
    exclude_pids: &[u32],
    stage: &str,
    allow_other_session: bool,
) -> Result<(), String> {
    let dlls = dll_candidates(repo, target);
    for pass in 1..=3 {
        let report = enumerate_candidates(target, &dlls, exclude_pids);
        for identity in &report.other_session {
            log_line(&format!(
                "INFO {stage} : autre instance pid {} ({}, session {}) d'un autre utilisateur ou d'une autre session : jamais fermée de force.",
                identity.pid, identity.exe_path, identity.session_id
            ));
        }
        for reason in &report.unverifiable {
            log_line(&format!("INFO {stage} : instance invérifiable : {reason}."));
        }
        if !report.unverifiable.is_empty() {
            return Err(format!(
                "{stage} : instance Pandia invérifiable ({}), mise à jour abandonnée proprement avant tout remplacement.",
                report.unverifiable.join(" ; ")
            ));
        }
        if !allow_other_session && !report.other_session.is_empty() {
            return Err(format!(
                "{stage} : Pandia tourne dans une autre session ou sous un autre utilisateur (pid {}), mise à jour abandonnée proprement, rien touché.",
                report
                    .other_session
                    .iter()
                    .map(|identity| identity.pid.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if report.closable.is_empty() {
            if pass > 1 {
                log_line(&format!("INFO {stage} : plus aucune autre instance, vérifié."));
            }
            return Ok(());
        }
        for held in &report.closable {
            let identity = held.identity();
            log_line(&format!(
                "INFO {stage} : ancienne instance pid {} ({}, création {}, session {}) : fermeture douce puis forcée vérifiée si besoin.",
                identity.pid, identity.exe_path, identity.creation_filetime, identity.session_id
            ));
            if held.close_graduated(
                std::time::Duration::from_secs(3),
                std::time::Duration::from_secs(5),
            ) {
                log_line(&format!(
                    "INFO {stage} : ancienne instance pid {} fermée, sortie vérifiée.",
                    identity.pid
                ));
            } else {
                return Err(format!(
                    "{stage} : ancienne instance pid {} impossible à fermer de façon vérifiée, mise à jour abandonnée proprement.",
                    identity.pid
                ));
            }
        }
    }
    Err(format!(
        "{stage} : des instances Pandia réapparaissent malgré les fermetures vérifiées, mise à jour abandonnée proprement."
    ))
}

/// Termine un processus de relance défaillant, seulement si son
/// identité relue sur handle prouve le même fichier exe que la
/// cible, même utilisateur, même session. Sinon, refus
/// journalisé : le rollback renommera l'exe plutôt que tirer
/// sur un PID douteux.
fn terminate_relaunch_pid(
    pid: u32,
    target: &Path,
    label: &str,
    expected: Option<&ProcessIdentity>,
) -> bool {
    #[cfg(windows)]
    {
        let Some(own) = current_identity() else {
            log_line(&format!(
                "INFO Relance {label} : identité de l'assistant illisible, pid {pid} non terminé."
            ));
            return false;
        };
        // Identité attendue exigée (relecture IA) : sans elle, le
        // PID a pu mourir et être réutilisé par un exemplaire
        // relancé manuellement du même exe ; on refuse de tirer,
        // l'énumération avant rollback fermera en gradué.
        let Some(expected) = expected else {
            log_line(&format!(
                "INFO Relance {label} : identité du pid {pid} non capturée au lancement, terminaison refusée par prudence."
            ));
            return false;
        };
        match open_verified(pid, Some(expected), true) {
            Ok(held) => {
                let identity = held.identity().clone();
                let ok = same_exe_file(
                    &identity.exe_path,
                    identity.exe_file,
                    &target.to_string_lossy(),
                    None,
                ) && classify_candidate(&identity, &own.sid, own.session_id)
                    == CandidateClass::SameUserSession;
                if !ok {
                    log_line(&format!(
                        "INFO Relance {label} : pid {pid} ({}, session {}) ne correspond pas à la cible, non terminé.",
                        identity.exe_path, identity.session_id
                    ));
                    return false;
                }
                let closed = held.terminate_and_wait(std::time::Duration::from_secs(5));
                log_line(&format!(
                    "INFO Relance {label} : pid {pid} {} avant rollback.",
                    if closed {
                        "terminé, sortie vérifiée"
                    } else {
                        "toujours présent malgré terminaison vérifiée"
                    }
                ));
                closed
            }
            Err(error) => {
                log_line(&format!(
                    "INFO Relance {label} : pid {pid} invérifiable ({error:?}), non terminé."
                ));
                false
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (target, label, expected);
        let _ = std::process::Command::new("kill")
            .args(["-9", &pid.to_string()])
            .output();
        !process_alive(pid)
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

/// Sauvegarde de l'ancien exe, à côté de la cible réellement
/// lancée (`Pandia.previous.exe` en installation,
/// `pandia-prototype.previous.exe` en développement), pour
/// revenir en arrière si la nouvelle version meurt à la relance.
pub fn previous_exe_for(target: &Path) -> PathBuf {
    if cfg!(windows) {
        target.with_extension("previous.exe")
    } else {
        target.with_extension("previous")
    }
}

/// Nom de mise à l'écart d'un exe défaillant verrouillé
/// (`Pandia.exe.dead`) : Windows refuse souvent de supprimer un
/// exécutable encore tenu (processus mourant, antivirus), mais
/// accepte de le renommer, ce qui libère le nom cible pour
/// restaurer l'ancienne version.
pub fn dead_exe_for(target: &Path) -> PathBuf {
    target.with_extension("exe.dead")
}

/// Dossier courant de relance : `rust/` en développement (la DLL
/// y vit, hors target/release), dossier de l'exe installé sinon
/// (`libmpv-2.dll` et `repo-path.txt` y sont conservés tels
/// quels, la mise à jour ne remplace que l'exécutable).
pub fn relaunch_workdir(repo: &Path, target: &Path) -> PathBuf {
    if target.starts_with(repo.join("rust").join("target")) {
        repo.join("rust")
    } else {
        target
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| repo.join("rust"))
    }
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
/// DLL libmpv candidates : voisine de la cible installée et
/// dans rust/ en développement. Sauvegardées avec l'exe,
/// restaurées ensemble en cas de rollback.
pub fn dll_candidates(repo: &Path, target: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = target.parent() {
        out.push(dir.join("libmpv-2.dll"));
    }
    let dev = repo.join("rust/libmpv-2.dll");
    if !out.contains(&dev) {
        out.push(dev);
    }
    out
}

pub struct InstallBackup {
    pub exe: Option<PathBuf>,
    pub dlls: Vec<(PathBuf, PathBuf)>,
}

fn install_staged_exe(repo: &Path, target: &Path) -> Result<InstallBackup, String> {
    let staged = staged_exe(repo);
    if !staged.is_file() {
        return Err(format!(
            "Exécutable compilé introuvable dans le staging : {}",
            staged.display()
        ));
    }
    if let Some(dir) = target.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("Dossier de destination impossible à créer : {e}"))?;
    }
    // Sauvegarde DLL dans le temporaire, par candidat existant.
    let mut dll_backups: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (i, dll) in dll_candidates(repo, target).into_iter().enumerate() {
        if dll.is_file() {
            let saved = std::env::temp_dir()
                .join(format!("pandia-libmpv-backup-{}-{i}.dll", std::process::id()));
            match retry_io("Sauvegarde libmpv-2.dll", || std::fs::copy(&dll, &saved)) {
                Ok(_) => {
                    log_line(&format!("INFO libmpv-2.dll sauvegardée : {} -> {}", dll.display(), saved.display()));
                    dll_backups.push((dll, saved));
                }
                Err(e) => return Err(format!("Sauvegarde libmpv-2.dll impossible ({}) : {e}", dll.display())),
            }
        }
    }
    write_update_state("swap-en-cours", target);
    // Swap par renommages (0.4.7), jamais suppression de l'exe
    // en place : copie du nouveau en `.new` dans le même
    // dossier, ancien renommé en `.previous` (Windows accepte
    // de renommer un exécutable encore tenu, là où il refuse de
    // le supprimer), puis `.new` renommé sur le nom cible. Le
    // `.previous` renommé EST la sauvegarde de rollback, octet
    // pour octet l'ancien exe. Tout échec remet l'ancien en
    // place par le renommage inverse avant de rendre la main.
    let incoming = target.with_extension("exe.new");
    let previous = previous_exe_for(target);
    let had_target = target.exists();
    let installed = (|| -> Result<(), String> {
        retry_io("Copie du nouvel exécutable", || std::fs::copy(&staged, &incoming))
            .map_err(|e| format!("Copie du nouvel exécutable impossible : {e}"))?;
        if had_target {
            // Reste d'un rollback précédent : le retirer pour
            // libérer le nom de sauvegarde ; s'il est verrouillé,
            // le mettre à l'écart en `.dead`.
            if previous.exists() && std::fs::remove_file(&previous).is_err() {
                let dead = dead_exe_for(target);
                let _ = std::fs::remove_file(&dead);
                let _ = std::fs::rename(&previous, &dead);
            }
            retry_io("Mise à l'écart de l'ancien exécutable", || {
                std::fs::rename(target, &previous)
            })
            .map_err(|e| format!("Ancien exécutable impossible à renommer en sauvegarde : {e}"))?;
        }
        match retry_io("Mise en place du nouvel exécutable", || {
            std::fs::rename(&incoming, target)
        }) {
            Ok(()) => Ok(()),
            Err(e) => {
                // Remettre l'ancien exe sur le nom cible avant
                // d'échouer : jamais de dossier sans lecteur.
                if had_target && previous.exists() {
                    match std::fs::rename(&previous, target) {
                        Ok(()) => log_line(
                            "INFO Ancien exécutable remis en place après échec du swap.",
                        ),
                        Err(restore_error) => log_line(&format!(
                            "INFO Ancien exécutable laissé en {} après échec du swap ({restore_error}).",
                            previous.display()
                        )),
                    }
                }
                Err(format!("Nouvel exécutable impossible à mettre en place : {e}"))
            }
        }
    })();
    if let Err(e) = installed {
        let _ = std::fs::remove_file(&incoming);
        restore_dll_backups(&dll_backups);
        return Err(e);
    }
    let backup = had_target.then(|| {
        log_line(&format!(
            "INFO Ancien exécutable renommé en sauvegarde : {}",
            previous.display()
        ));
        previous
    });
    log_line(&format!(
        "INFO Nouvel exécutable en place par renommage : {} (libmpv-2.dll voisine conservée).",
        target.display()
    ));
    write_update_state("nouvel-exe-en-place", target);
    Ok(InstallBackup { exe: backup, dlls: dll_backups })
}

fn restore_dll_backups(dlls: &[(PathBuf, PathBuf)]) {
    for (dll, saved) in dlls {
        if saved.is_file() {
            match retry_io("Restauration libmpv-2.dll", || std::fs::copy(saved, dll)) {
                Ok(_) => log_line(&format!("INFO libmpv-2.dll restaurée : {}", dll.display())),
                Err(e) => log_line(&format!("INFO Restauration libmpv-2.dll impossible ({}) : {e}", dll.display())),
            }
        }
    }
}

fn restore_previous_exe(target: &Path, backup: &Path) -> Result<(), String> {
    let incoming = target.with_extension("exe.new");
    std::fs::copy(backup, &incoming)
        .map_err(|e| format!("Restauration de l'ancien exécutable impossible : {e}"))?;

    // Retirer l'exe défaillant. S'il est verrouillé (processus
    // mourant, antivirus, indexeur), Windows refuse souvent la
    // suppression mais accepte le renommage : le mettre à
    // l'écart en `.dead` libère le nom cible sans attendre.
    let mut dead: Option<PathBuf> = None;
    if target.exists() {
        if let Err(remove_error) = std::fs::remove_file(target) {
            let dead_path = dead_exe_for(target);
            // Reste d'une restauration précédente : le retirer
            // d'abord, sinon le renommage échoue sur la collision.
            let _ = std::fs::remove_file(&dead_path);
            match std::fs::rename(target, &dead_path) {
                Ok(()) => {
                    log_line(&format!(
                        "INFO Exécutable défaillant verrouillé renommé à l'écart : {} (suppression refusée : {remove_error}).",
                        dead_path.display()
                    ));
                    dead = Some(dead_path);
                }
                Err(rename_error) => {
                    let _ = std::fs::remove_file(&incoming);
                    return Err(format!(
                        "Exécutable défaillant impossible à retirer ({remove_error}) ni à renommer en {} ({rename_error}).",
                        dead_path.display()
                    ));
                }
            }
        }
    }

    match std::fs::rename(&incoming, target) {
        Ok(()) => Ok(()),
        Err(rename_error) => {
            let _ = std::fs::remove_file(&incoming);
            // Dernier essai : copie directe de la sauvegarde sur
            // le nom cible, désormais libre.
            match std::fs::copy(backup, target) {
                Ok(_) => {
                    log_line(&format!(
                        "INFO Ancien exécutable restauré par copie directe (renommage refusé : {rename_error})."
                    ));
                    Ok(())
                }
                Err(copy_error) => {
                    // Remettre l'exe défaillant à sa place plutôt
                    // que laisser le dossier sans exécutable.
                    let rollback = dead.as_ref().map(|dead_path| {
                        std::fs::rename(dead_path, target)
                            .map(|()| "exécutable défaillant remis en place".to_string())
                            .unwrap_or_else(|e| {
                                format!(
                                    "exécutable défaillant laissé en {} ({e})",
                                    dead_path.display()
                                )
                            })
                    });
                    Err(format!(
                        "Ancien exécutable impossible à remettre en place (renommage : {rename_error} ; copie : {copy_error}{}).",
                        rollback
                            .map(|message| format!(" ; {message}"))
                            .unwrap_or_default()
                    ))
                }
            }
        }
    }
}

/// Verrou anti double mise à jour : fichier créé en exclusif
/// au clic, retiré par l'assistant à la fin. Périmé après 2 h
/// (assistant tué), il ne bloque plus les tentatives suivantes.
pub fn update_lock_path() -> PathBuf {
    std::env::temp_dir().join("pandia-update.lock")
}

fn acquire_update_lock() -> Result<PathBuf, String> {
    let path = update_lock_path();
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
        Ok(mut f) => {
            let _ = writeln!(f, "{}", std::process::id());
            Ok(path)
        }
        Err(_) => {
            let stale = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .map(|m| m.elapsed().map(|a| a.as_secs() > 2 * 3600).unwrap_or(false))
                .unwrap_or(false);
            if stale {
                let _ = std::fs::remove_file(&path);
                return acquire_update_lock();
            }
            Err("Une mise à jour est déjà en cours.".into())
        }
    }
}

/// Manifeste d'état du swap, écrit avant chaque étape : si
/// l'assistant est tué en plein remplacement, le journal et ce
/// fichier disent exactement où il s'est arrêté.
pub fn update_state_path() -> PathBuf {
    std::env::temp_dir().join("pandia-update-state.txt")
}

fn write_update_state(step: &str, target: &Path) {
    let _ = std::fs::write(
        update_state_path(),
        format!("etape={step}\ncible={}\nassistant={}\n", target.display(), std::process::id()),
    );
    log_line(&format!("INFO État mise à jour : {step} (cible {}).", target.display()));
}

/// Réessais bornés sur verrou transitoire (antivirus, indexeur) :
/// erreurs Windows 5/32/33 typiques, backoff court, journalisé.
fn retry_io<T>(label: &str, mut op: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let delays = [100u64, 250, 500, 1000, 2000, 4000];
    let mut attempt = 0;
    loop {
        match op() {
            Ok(v) => return Ok(v),
            Err(e) if attempt < delays.len() => {
                log_line(&format!(
                    "INFO {label} verrouillé ({e}), nouvel essai dans {} ms.",
                    delays[attempt]
                ));
                std::thread::sleep(std::time::Duration::from_millis(delays[attempt]));
                attempt += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

/// Preuve « prête » de la nouvelle version : fichier écrit par
/// Pandia relancée après fenêtre créée et chargement libmpv
/// tenté, avec nonce unique de la tentative. Fonction pure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyProof {
    pub nonce: String,
    pub pid: u32,
    pub version: String,
    pub mpv_ok: bool,
}

pub fn parse_ready_proof(content: &str) -> Option<ReadyProof> {
    let mut nonce = None;
    let mut pid = None;
    let mut version = None;
    let mut mpv_ok = None;
    for line in content.lines() {
        let (k, v) = line.split_once('=')?;
        match k.trim() {
            "nonce" => nonce = Some(v.trim().to_string()),
            "pid" => pid = v.trim().parse().ok(),
            "version" => version = Some(v.trim().to_string()),
            "mpv" => mpv_ok = Some(v.trim() == "ok"),
            _ => {}
        }
    }
    Some(ReadyProof { nonce: nonce?, pid: pid?, version: version?, mpv_ok: mpv_ok? })
}

/// Arguments `--update-ready <fichier> <nonce>` transmis à la
/// nouvelle version relancée par l'assistant.
pub fn parse_update_ready(args: &[String]) -> Option<(PathBuf, String)> {
    let i = args.iter().position(|a| a == "--update-ready")?;
    let file = PathBuf::from(args.get(i + 1)?);
    let nonce = args.get(i + 2)?.clone();
    if nonce.is_empty() || !is_absolute_argument(&file) {
        return None;
    }
    Some((file, nonce))
}

/// Écrit la preuve prête de façon atomique (temporaire + rename).
pub fn write_ready_proof(file: &Path, nonce: &str, version: &str, mpv_ok: bool) {
    let tmp = file.with_extension("ready.tmp");
    let content = format!(
        "nonce={nonce}\npid={}\nversion={version}\nmpv={}\n",
        std::process::id(),
        if mpv_ok { "ok" } else { "ko" }
    );
    if std::fs::write(&tmp, content).is_ok() {
        let _ = std::fs::remove_file(file);
        if retry_io("Écriture preuve prête", || std::fs::rename(&tmp, file)).is_err() {
            log_line("INFO Preuve prête impossible à écrire.");
        }
    }
}

/// Fenêtre de vérification d'une relance : assez longue pour
/// attraper une mort différée (DLL manquante, job qui tue après
/// coup), assez courte pour ne pas retarder le verdict.
pub const RELAUNCH_VERIFY_WINDOW: std::time::Duration = std::time::Duration::from_secs(5);

/// Relance Pandia détaché (même fonction que l'assistant :
/// sortie du Job Object, flux coupés), chemin absolu de la
/// cible réellement lancée, dossier courant selon
/// `relaunch_workdir`, puis vérifie que le nouveau processus
/// reste vivant et, pour la nouvelle version, écrit sa preuve
/// prête. Un spawn accepté ne prouve rien : l'ancien bug
/// relançait un processus tué aussitôt par le job, sans que
/// personne le voie.
///
/// Sans doublon (0.4.7) : avant de relancer, les autres
/// instances du même fichier exe ou détentrices de la DLL sont
/// fermées en gradué vérifié (même utilisateur/session) ; un
/// autre utilisateur est journalisé sans être touché, une
/// instance invérifiable fait échouer la relance plutôt que
/// créer un doublon. Preuve par identité : handle enfant
/// (`try_wait`) quand il existe, sinon énumération par fichier
/// exe + SID + session sur handle tenu — jamais par nom
/// d'image. La preuve prête exige en plus nonce, PID nouveau
/// concordant, identité exe/utilisateur/session vérifiée et
/// survie après preuve.
fn relaunch_verified(repo: &Path, target: &Path, label: &str, require_ready: bool, progress: &ProgressCallback) -> Result<u32, String> {
    let exe = absolute(target);
    if !exe.is_file() {
        return Err(format!("Exécutable introuvable : {}", exe.display()));
    }
    close_other_instances(
        repo,
        &exe,
        &[std::process::id()],
        &format!("Avant relance {label}"),
        true,
    )?;
    if require_ready {
        emit(progress, PROGRESS_RELAUNCH, "Redémarrage de Pandia…");
    }
    let workdir = absolute(&relaunch_workdir(repo, &exe));
    log_line(&format!(
        "INFO Relance {label} : {} (dossier {})",
        exe.display(),
        workdir.display()
    ));
    // Preuve prête exigée pour la nouvelle version : nonce
    // unique, fichier écrit par Pandia après fenêtre + libmpv.
    let nonce = format!("{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    let ready_file = std::env::temp_dir().join(format!("pandia-ready-{nonce}.ready"));
    let _ = std::fs::remove_file(&ready_file);
    let args: Vec<String> = if require_ready {
        vec!["--update-ready".into(), ready_file.to_string_lossy().into_owned(), nonce.clone()]
    } else {
        Vec::new()
    };
    // Visible=true : tâche planifiée interactive si le breakaway
    // est refusé, jamais WMI (session 0 invisible).
    let mut spawned = spawn_outside_job(
        &exe,
        &args,
        &workdir,
        &format!("Relance {label}"),
        true,
    )
    .map_err(|e| format!("Relance {label} impossible ({}) : {e}", exe.display()))?;
    let deadline = std::time::Instant::now() + RELAUNCH_VERIFY_WINDOW;
    let result = if let Some(child) = &mut spawned.child {
        let pid = child.id();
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
            None => {
                log_line(&format!(
                    "INFO Relance {label} vérifiée : pid {pid} toujours en cours après 5 s (try_wait, lancement {}).",
                    spawned.method
                ));
                Ok(pid)
            }
            Some(e) if process_alive(pid) => {
                log_line(&format!(
                    "INFO Relance {label} vérifiée : pid {pid} vivant après 5 s (try_wait en erreur : {e})."
                ));
                Ok(pid)
            }
            Some(e) => Err(format!(
                "Relance {label} : pid {pid} invérifiable après 5 s (try_wait : {e})."
            )),
        }
    } else {
        // Pas de handle enfant (tâche planifiée) : retrouver le
        // processus par identité de fichier exe + utilisateur +
        // session, handle tenu, le suivre pendant la fenêtre.
        // Vu vivant puis disparu avant la fin = mort différée ;
        // jamais vu = échec ; vivant à la fin = vérifié.
        let dlls = dll_candidates(repo, &exe);
        let mut seen: Option<HeldProcess> = None;
        loop {
            if seen.is_none() {
                let report =
                    enumerate_candidates(&exe, &dlls, &[std::process::id()]);
                seen = report.closable.into_iter().next();
                if let Some(held) = &seen {
                    let identity = held.identity();
                    log_line(&format!(
                        "INFO Relance {label} : processus retrouvé par identité, pid {}, création {}, session {}, exe {}.",
                        identity.pid,
                        identity.creation_filetime,
                        identity.session_id,
                        identity.exe_path
                    ));
                }
            }
            if let Some(held) = &seen {
                if !held.is_alive() && std::time::Instant::now() < deadline {
                    break Err(format!(
                        "Relance {label} : pid {} disparu pendant la fenêtre de vérification de 5 s (lancement {}).",
                        held.pid(),
                        spawned.method
                    ));
                }
            }
            if std::time::Instant::now() >= deadline {
                break match seen {
                    Some(held) if held.is_alive() => {
                        log_line(&format!(
                            "INFO Relance {label} vérifiée : pid {} vivant après 5 s, identité de fichier concordante (lancement {}).",
                            held.pid(),
                            spawned.method
                        ));
                        Ok(held.pid())
                    }
                    Some(held) => Err(format!(
                        "Relance {label} : pid {} mort pendant la fenêtre de vérification de 5 s (lancement {}).",
                        held.pid(),
                        spawned.method
                    )),
                    None => Err(format!(
                        "Relance {label} : aucun processus du fichier {} vu pendant 5 s (lancement {}).",
                        exe.display(),
                        spawned.method
                    )),
                };
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    };
    if let Some(name) = &spawned.task_name {
        delete_scheduled_task(name, &workdir);
    }
    let pid = result?;
    if !require_ready {
        return Ok(pid);
    }
    // Identité du processus lancé capturée maintenant, handle
    // relu : toute terminaison ultérieure l'exigera en faisceau
    // complet, un PID réutilisé entre-temps ne sera jamais tué.
    let launched_identity = match open_verified(pid, None, false) {
        Ok(held) => Some(held.identity().clone()),
        Err(error) => {
            log_line(&format!(
                "INFO Relance {label} : identité du pid {pid} non capturée ({error:?}), aucune terminaison par PID ne sera tentée."
            ));
            None
        }
    };
    emit(progress, PROGRESS_SURVIVAL, "Vérification du démarrage…");
    // Attente preuve prête, 30 s max : Defender scanne souvent
    // le nouvel exe au premier lancement, 5 s donnaient de faux
    // échecs. Nonce + PID nouveau + identité vérifiée + libmpv
    // tranchent, pas le nom d'image.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        if let Ok(content) = std::fs::read_to_string(&ready_file) {
            if let Some(proof) = parse_ready_proof(&content) {
                if proof.nonce == nonce {
                    let _ = std::fs::remove_file(&ready_file);
                    if proof.pid != pid {
                        // PID inconnu : jamais terminé à l'aveugle,
                        // l'énumération avant rollback fermera les
                        // instances du même exe en gradué vérifié.
                        log_line(&format!(
                            "INFO Relance {label} : preuve prête d'un pid inconnu {}, non terminé par prudence.",
                            proof.pid
                        ));
                        return Err(format!("Relance {label} : preuve prête d'un autre pid {} (attendu {pid}, nouveau processus).", proof.pid));
                    }
                    // Identité du processus prouvé : même fichier
                    // exe, même utilisateur, même session, handle
                    // tenu pendant la survie après preuve.
                    let held = match open_verified(proof.pid, None, true) {
                        Ok(held) => {
                            let identity = held.identity().clone();
                            let own = current_identity();
                            let ok = same_exe_file(
                                &identity.exe_path,
                                identity.exe_file,
                                &exe.to_string_lossy(),
                                None,
                            ) && own.as_ref().is_some_and(|own| {
                                classify_candidate(&identity, &own.sid, own.session_id)
                                    == CandidateClass::SameUserSession
                            });
                            let matches_launched = launched_identity
                                .as_ref()
                                .is_none_or(|expected| {
                                    crate::process::identity_matches(expected, &identity)
                                });
                            if !ok || !matches_launched {
                                return Err(format!(
                                    "Relance {label} : preuve prête du pid {} mais identité divergente ({}, session {}).",
                                    proof.pid, identity.exe_path, identity.session_id
                                ));
                            }
                            Some(held)
                        }
                        Err(error) => {
                            #[cfg(windows)]
                            {
                                return Err(format!(
                                    "Relance {label} : preuve prête reçue mais pid {} invérifiable ({error:?}).",
                                    proof.pid
                                ));
                            }
                            #[cfg(not(windows))]
                            {
                                let _ = error;
                                None
                            }
                        }
                    };
                    let alive = held
                        .as_ref()
                        .map(|held| held.is_alive())
                        .unwrap_or_else(|| process_alive(proof.pid));
                    if !alive {
                        return Err(format!("Relance {label} : preuve prête reçue mais pid {} déjà mort.", proof.pid));
                    }
                    if !proof.mpv_ok {
                        let dll_existed = dll_candidates(repo, target).iter().any(|d| d.is_file());
                        if dll_existed {
                            if let Some(held) = &held {
                                held.terminate_and_wait(std::time::Duration::from_secs(5));
                            } else {
                                terminate_relaunch_pid(proof.pid, &exe, label, launched_identity.as_ref());
                            }
                            return Err(format!("Relance {label} : fenêtre ouverte mais libmpv non chargée malgré DLL présente (version {}).", proof.version));
                        }
                        log_line(&format!("INFO Relance {label} prête en mode dégradé sans libmpv (aucune DLL présente, version {}).", proof.version));
                    }
                    emit(progress, PROGRESS_PROOF, "Presque terminé…");
                    // Survie courte après preuve : un plantage
                    // juste après l'écriture ne doit pas valider.
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    let alive = held
                        .as_ref()
                        .map(|held| held.is_alive())
                        .unwrap_or_else(|| process_alive(proof.pid));
                    if !alive {
                        return Err(format!("Relance {label} : pid {} mort juste après preuve prête.", proof.pid));
                    }
                    log_line(&format!(
                        "INFO Relance {label} prouvée prête : pid nouveau {}, version {}, libmpv {}, identité vérifiée.",
                        proof.pid, proof.version, if proof.mpv_ok { "ok" } else { "ko" }
                    ));
                    return Ok(proof.pid);
                }
            }
        }
        if let Some(child) = &mut spawned.child {
            if let Ok(Some(status)) = child.try_wait() {
                return Err(format!("Relance {label} : pid {pid} mort avant preuve prête (statut {status})."));
            }
        }
        if !process_alive(pid) && spawned.child.is_none() {
            // Tâche planifiée : pid retrouvé par identité, sa
            // disparition avant preuve = mort différée.
            return Err(format!("Relance {label} : pid {pid} disparu avant preuve prête."));
        }
        if std::time::Instant::now() >= deadline {
            // Terminer avant rollback, sur handle vérifié :
            // restaurer exe+DLL sous la nouvelle version vivante
            // créerait un doublon mixte.
            if let Some(child) = &mut spawned.child {
                let _ = child.kill();
                let _ = child.wait();
            } else {
                terminate_relaunch_pid(pid, &exe, label, launched_identity.as_ref());
            }
            return Err(format!("Relance {label} : aucune preuve prête en 30 s (fenêtre/libmpv non confirmés), processus arrêté avant rollback."));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// Échec de mise à jour : relancer l'ancienne version et le
/// prouver, journaliser l'échec en dernier pour le statut au
/// prochain démarrage.
fn fail_and_relaunch_old(repo: &Path, target: &Path, error: &str, progress: &ProgressCallback) {
    write_update_state("echec-rollback", target);
    // Rollback : pourcentage gelé là où il est, seul le texte
    // annonce la restauration, jamais de barre qui recule.
    progress(UpdateProgress::frozen("Restauration de l'ancienne version…"));
    match relaunch_verified(repo, target, "ancienne version", false, progress) {
        Ok(pid) => {
            progress(UpdateProgress::frozen("Ancienne version relancée"));
            log_line(&format!(
                "ÉCHEC {error} Ancienne version relancée et vérifiée (pid {pid}) ; le bouton reproposera la recompilation."
            ))
        }
        Err(relaunch_error) => {
            progress(UpdateProgress::frozen("Échec de la mise à jour"));
            log_line(&format!("ÉCHEC {error} {relaunch_error}"))
        }
    }
    let _ = std::fs::remove_file(update_lock_path());
}

/// Mode assistant, exécuté par la copie temporaire : handshake,
/// attente de la fermeture de Pandia, tirage de `main`,
/// compilation dans le staging, remplacement de l'exe, relance
/// vérifiée. En cas d'échec, l'ancienne version est restaurée et
/// relancée ; au prochain lancement, le bouton reproposera la
/// recompilation grâce au hash compilé.
pub fn run_self_update(pid: u32, repo: &Path, target: Option<&Path>) {
    run_self_update_with_progress(pid, repo, target, None, &no_progress());
}

/// Même protocole, avec émission de la progression vers l'écran
/// de chargement de l'assistant (voir constantes PROGRESS_*).
/// Le callback ne change aucun garde-fou : hors Job Object,
/// handshake, rollback et preuve prête sont inchangés.
pub fn run_self_update_with_progress(
    pid: u32,
    repo: &Path,
    target: Option<&Path>,
    parent_identity: Option<&ProcessIdentity>,
    progress: &ProgressCallback,
) {
    let repo = absolute(repo);
    let repo = repo.as_path();
    // Cible réellement lancée ; repli historique dépôt si un
    // ancien assistant n'a pas transmis la cible.
    let target = absolute(target.unwrap_or(&app_exe(repo)));
    let target = target.as_path();
    let assistant_pid = std::process::id();
    emit(progress, PROGRESS_ASSISTANT, "Fermeture de Pandia…");
    // Handle du parent ouvert AVANT le handshake (0.4.7) :
    // identité transmise exigée en faisceau complet, ou relue
    // sur ce handle si un parent ancien ne l'a pas transmise.
    // Le handshake ne part qu'ensuite : le parent ne se ferme
    // que sur un assistant qui tient déjà son handle.
    let parent = if pid == assistant_pid {
        ParentHandle::AlreadyGone
    } else {
        open_parent_handle(pid, parent_identity, target)
    };
    // Handshake : le parent ne se ferme que sur cette
    // preuve que l'assistant tourne vraiment. La fenêtre de
    // chargement est déjà ouverte à ce stade (main.rs).
    let handshake = handshake_path(pid);
    if let Err(e) = std::fs::write(&handshake, assistant_pid.to_string()) {
        log_line(&format!(
            "ÉCHEC Handshake assistant impossible à écrire ({}) : {e}",
            handshake.display()
        ));
        progress(UpdateProgress::frozen("Mise à jour annulée"));
        let _ = std::fs::remove_file(update_lock_path());
        return;
    }
    log_line(&format!(
        "INFO Assistant démarré : pid assistant {assistant_pid}, attente du pid parent {pid}, dépôt {}, cible {}",
        repo.display(),
        target.display()
    ));
    // Attente de la fin du parent sur le handle tenu : watchdog
    // du parent d'abord, grâce courte de 6 s, fermeture forcée
    // vérifiée sur le handle, abandon à 15 s (voir
    // parent_close_action). Sans fermeture, on n'essaie pas de
    // remplacer l'exe, et on ne relance pas un doublon.
    let closed = wait_parent_closed(pid, &parent);
    let _ = std::fs::remove_file(&handshake);
    if !closed {
        log_line(&format!(
            "ÉCHEC Pandia (pid {pid}) toujours ouvert : mise à jour abandonnée, rien touché."
        ));
        progress(UpdateProgress::frozen("Mise à jour annulée — Pandia toujours ouvert"));
        let _ = std::fs::remove_file(update_lock_path());
        return;
    }
    log_line("INFO Pandia fermé, vérification des autres instances.");
    // Anciennes instances (même fichier exe ou DLL Pandia)
    // fermées avant le tirage : un zombie verrouillant l'exe ou
    // la DLL, ou un doublon qui survivrait à la relance, est
    // traité maintenant, pas découvert au remplacement. Autre
    // utilisateur/session ou invérifiable : abandon propre,
    // ancienne version relancée dans notre session.
    if let Err(e) = close_other_instances(
        repo,
        target,
        // Parent non exclu : déjà fermé et prouvé ; si son PID a
        // été réutilisé par un nouvel exemplaire, l'énumération
        // doit le voir et le fermer en vérifié.
        &[assistant_pid],
        "Avant téléchargement",
        false,
    ) {
        fail_and_relaunch_old(repo, target, &e, progress);
        return;
    }
    emit(progress, PROGRESS_PARENT_CLOSED, "Téléchargement de la nouvelle version…");

    // Tirage puis compilation, étapes scindées pour la
    // progression : pull 25 → 35, compilation asymptote vers 75
    // (cible calculée par l'interface), terminée 80.
    emit(progress, PROGRESS_PULL_START, "Téléchargement de la nouvelle version…");
    if let Err(e) = run_logged(
        repo,
        "git",
        &["pull", "--ff-only", "origin", "main"],
        "git pull",
        std::time::Duration::from_secs(180),
    ) {
        fail_and_relaunch_old(repo, target, &e, progress);
        return;
    }
    progress(UpdateProgress::building(
        PROGRESS_PULL_DONE,
        "Compilation de la nouvelle version…",
    ));
    let staging = staging_target_dir(repo);
    let staging_arg = staging.to_string_lossy().into_owned();
    if let Err(e) = run_logged(
        &repo.join("rust"),
        "cargo",
        &["build", "--release", "--target-dir", &staging_arg],
        "cargo build --release (staging)",
        // Borne généreuse pour un HDD modeste, mais une borne :
        // une compilation coincée ne bloque pas l'écran pour
        // toujours, le rollback relance l'ancienne version.
        std::time::Duration::from_secs(30 * 60),
    ) {
        fail_and_relaunch_old(repo, target, &e, progress);
        return;
    }
    emit(progress, PROGRESS_BUILD_DONE, "Compilation terminée…");
    // Re-vérification juste avant le remplacement : une instance
    // relancée manuellement pendant la compilation (ou un
    // détenteur de DLL apparu entre-temps) est fermée en gradué
    // vérifié, un autre utilisateur fait avorter avant le swap.
    if let Err(e) = close_other_instances(
        repo,
        target,
        &[assistant_pid],
        "Avant remplacement",
        false,
    ) {
        fail_and_relaunch_old(repo, target, &e, progress);
        return;
    }
    log_line("INFO Compilation staging réussie, remplacement de l'exécutable.");
    emit(progress, PROGRESS_INSTALL_START, "Installation de la nouvelle version…");
    let backup = match install_staged_exe(repo, target) {
        Ok(backup) => backup,
        Err(e) => {
            fail_and_relaunch_old(repo, target, &e, progress);
            return;
        }
    };
    emit(progress, PROGRESS_INSTALL_DONE, "Redémarrage de Pandia…");
    match relaunch_verified(repo, target, "nouvelle version", true, progress) {
        Ok(new_pid) => {
            // 100 % seulement ici : relaunch_verified ne revient
            // qu'après preuve prête + 2 s de survie.
            emit(progress, PROGRESS_DONE, "Mise à jour terminée");
            // Relance vérifiée : la sauvegarde a fait son office.
            // La retirer garde le dossier installé propre
            // (Pandia.exe, libmpv-2.dll, repo-path.txt seulement).
            if let Some(previous) = &backup.exe {
                let _ = std::fs::remove_file(previous);
            }
            for (_, saved) in &backup.dlls {
                let _ = std::fs::remove_file(saved);
            }
            write_update_state("succes", target);
            let _ = std::fs::remove_file(update_state_path());
            let _ = std::fs::remove_file(update_lock_path());
            // Même ménage pour un `.dead` laissé par une
            // restauration précédente, une fois déverrouillé.
            let _ = std::fs::remove_file(dead_exe_for(target));
            log_line(&format!(
                "SUCCÈS Mise à jour terminée, nouvelle version relancée et vérifiée (pid {new_pid})."
            ));
        }
        Err(e) => {
            // Nouvelle version morte dès la relance : remettre
            // l'ancienne en place avant de la relancer. Le
            // pourcentage se gèle dès l'annonce de restauration.
            progress(UpdateProgress::frozen("Restauration de l'ancienne version…"));
            restore_dll_backups(&backup.dlls);
            if let Some(previous) = &backup.exe {
                match restore_previous_exe(target, previous) {
                    Ok(()) => log_line(
                        "INFO Ancien exécutable restauré après échec de relance.",
                    ),
                    Err(restore_error) => {
                        progress(UpdateProgress::frozen("Échec de la mise à jour"));
                        log_line(&format!("ÉCHEC {e} {restore_error}"));
                        return;
                    }
                }
            }
            fail_and_relaunch_old(repo, target, &e, progress);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progression_mapping_strictement_croissant() {
        let steps = [
            PROGRESS_CLICK,
            PROGRESS_DECISION,
            PROGRESS_ASSISTANT,
            PROGRESS_PARENT_CLOSED,
            PROGRESS_PULL_START,
            PROGRESS_PULL_DONE,
            PROGRESS_BUILD_CAP,
            PROGRESS_BUILD_DONE,
            PROGRESS_INSTALL_START,
            PROGRESS_INSTALL_DONE,
            PROGRESS_RELAUNCH,
            PROGRESS_SURVIVAL,
            PROGRESS_PROOF,
            PROGRESS_DONE,
        ];
        assert_eq!(steps[0], 5.0);
        assert_eq!(*steps.last().unwrap(), 100.0);
        for pair in steps.windows(2) {
            assert!(pair[0] < pair[1], "mapping non croissant : {pair:?}");
        }
    }

    #[test]
    fn progression_cible_monotone_et_affichee_sans_recul() {
        let mut tracker = ProgressTracker::new(0.0);
        let mut last = 0.0;
        for target in [5.0, 10.0, 7.0, 15.0, 35.0, 20.0, 80.0, 100.0] {
            tracker.set_target(target);
            for _ in 0..600 {
                let shown = tracker.advance(0.016);
                assert!(shown >= last, "recul : {last} -> {shown}");
                assert!(shown <= tracker.target(), "dépassement de la cible");
                last = shown;
            }
        }
        assert_eq!(tracker.displayed(), 100.0);
        assert_eq!(tracker.percent(), 100);
    }

    #[test]
    fn progression_lissage_doux_et_pourcentage_plancher() {
        let mut tracker = ProgressTracker::new(0.0);
        tracker.set_target(PROGRESS_PULL_DONE);
        // Un seul tick 16 ms : avance visible mais loin de la
        // cible, pourcentage entier en plancher.
        let shown = tracker.advance(0.016);
        assert!(shown > 0.0 && shown < 2.0, "premier tick : {shown}");
        assert_eq!(tracker.percent(), shown.floor() as i32);
        // dt aberrant borné : pas de saut d'un coup.
        let before = tracker.displayed();
        tracker.advance(10.0);
        assert!(tracker.displayed() - before <= MAX_SPEED_PER_SEC * MAX_DT_SECS + 0.001);
        // Convergence exacte sur une cible intermédiaire.
        for _ in 0..2000 {
            tracker.advance(0.016);
        }
        assert_eq!(tracker.displayed(), PROGRESS_PULL_DONE);
        assert_eq!(tracker.percent(), 35);
    }

    #[test]
    fn progression_gelee_ne_bouge_plus() {
        let mut tracker = ProgressTracker::new(PROGRESS_ASSISTANT);
        tracker.set_target(60.0);
        for _ in 0..30 {
            tracker.advance(0.016);
        }
        let frozen_at = tracker.displayed();
        tracker.freeze();
        tracker.set_target(100.0);
        for _ in 0..600 {
            assert_eq!(tracker.advance(0.016), frozen_at);
        }
        assert!(tracker.is_frozen());
    }

    #[test]
    fn compilation_asymptote_monotone_sous_plafond() {
        assert_eq!(build_progress(0.0), PROGRESS_PULL_DONE);
        assert_eq!(build_progress(-5.0), PROGRESS_PULL_DONE);
        let mut last = build_progress(0.0);
        for secs in [1.0, 10.0, 45.0, 90.0, 120.0, 300.0, 3600.0] {
            let value = build_progress(secs);
            assert!(value >= last, "asymptote en recul à {secs} s");
            if secs <= 120.0 {
                assert!(value > last, "asymptote figée trop tôt à {secs} s");
            }
            assert!(value < PROGRESS_BUILD_CAP, "plafond atteint à {secs} s");
            last = value;
        }
        // Ordres de grandeur annoncés : ~60 % à 45 s, ~72 % à 2 min.
        assert!((build_progress(45.0) - 60.3).abs() < 0.5);
        assert!((build_progress(120.0) - 72.2).abs() < 0.5);
    }

    #[test]
    fn fermeture_parent_decision_sure() {
        use ParentCloseAction::*;
        // Parti : fermé, quel que soit le délai.
        assert_eq!(parent_close_action(1.0, false, false), Closed);
        assert_eq!(parent_close_action(20.0, false, true), Closed);
        // Grâce courte : le watchdog du parent travaille d'abord.
        assert_eq!(parent_close_action(5.9, true, false), Wait);
        // Toujours vivant après la grâce : fermeture forcée sur
        // le handle tenu, une seule fois.
        assert_eq!(parent_close_action(6.0, true, false), KillParent);
        assert_eq!(parent_close_action(10.0, true, true), Wait);
        // Abandon borné à 15 s, fini l'attente de 60 s.
        assert_eq!(parent_close_action(15.0, true, true), Abandon);
        assert_eq!(parent_close_action(15.0, true, false), Abandon);
    }

    #[test]
    fn preuve_prete_parsee_et_nonce_exige() {
        let proof = parse_ready_proof("nonce=abc-123\npid=42\nversion=0.4.3\nmpv=ok\n").unwrap();
        assert_eq!(proof.nonce, "abc-123");
        assert_eq!(proof.pid, 42);
        assert!(proof.mpv_ok);
        assert!(parse_ready_proof("pid=42\n").is_none());
        let args: Vec<String> = ["pandia", "--update-ready", "/tmp/pandia-ready-x.ready", "abc"]
            .iter().map(|s| s.to_string()).collect();
        assert!(parse_update_ready(&args).is_some());
        let bad: Vec<String> = ["pandia", "--update-ready", "relatif.ready", "abc"]
            .iter().map(|s| s.to_string()).collect();
        assert!(parse_update_ready(&bad).is_none());
    }

    #[test]
    fn restauration_renomme_en_dead_si_cible_non_supprimable() {
        let base = std::env::temp_dir().join(format!(
            "pandia-restore-dead-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let target = base.join("Pandia.exe");
        let backup = base.join("Pandia.previous.exe");
        std::fs::write(&backup, b"ancienne version").unwrap();
        // Cible non supprimable par remove_file mais renommable,
        // comme un exe verrouillé sous Windows : un dossier joue
        // ce rôle de façon portable pour le test.
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("verrou"), b"tenu").unwrap();
        // Reste `.dead` d'une tentative précédente : remplacé.
        std::fs::write(dead_exe_for(&target), b"reste").unwrap();

        restore_previous_exe(&target, &backup).unwrap();

        assert_eq!(std::fs::read(&target).unwrap(), b"ancienne version");
        assert!(dead_exe_for(&target).join("verrou").is_file());
        let _ = std::fs::remove_dir_all(&base);
    }
}
