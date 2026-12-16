//! Identité et fermeture fiable des processus Pandia (0.4.7).
//!
//! Leçon de l'audit fermeture : un PID seul ne prouve rien (il est
//! réutilisé), un nom d'image seul ne prouve rien (même nom,
//! autre dossier, autre utilisateur), et `taskkill /PID` rouvre le
//! processus par numéro au moment de tuer — course perdue
//! d'avance si le PID a changé de propriétaire entre la
//! vérification et le tir.
//!
//! Ici, l'identité d'un processus Pandia est un faisceau :
//! PID + heure de création FILETIME + chemin de l'exécutable
//! (et identité du fichier quand elle est lisible : volume +
//! index) + SID de l'utilisateur + session Windows. L'assistant
//! de mise à jour ouvre un **handle** sur le parent tôt, avant le
//! handshake, le tient pendant toute l'attente, revérifie
//! l'identité **sur ce handle** juste avant de terminer, et
//! termine par `TerminateProcess(handle)` suivi d'un
//! `WaitForSingleObject` borné. Jamais de nom seul, jamais de
//! PID seul, jamais un processus d'un autre utilisateur ou
//! d'une autre session : ceux-là font avorter proprement la
//! mise à jour avant tout remplacement, journal à l'appui.
//!
//! Aucune dépendance ajoutée : FFI Win32 directe (kernel32,
//! advapi32, psapi, user32), comme `libmpv` est chargé à la
//! main. Hors Windows, la logique pure (comparaisons,
//! normalisation, classification) reste testée et les fonctions
//! système se dégradent en « invérifiable » plutôt qu'en faux
//! positif : dans le doute, on ne tue rien.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

// --- Identité d'un processus ---

/// Identité complète d'un processus, telle que transmise par le
/// parent à l'assistant et relue sur le handle tenu par
/// l'assistant. `exe_file` = (numéro de série du volume, index
/// du fichier) quand lisible : il reconnaît le même fichier
/// derrière deux chemins (lien dur, jonction), mais il est lu
/// sur le chemin, donc un exécutable remplacé entre-temps peut
/// le faire différer alors que le processus est bien le bon —
/// c'est pourquoi un chemin identique suffit à valider
/// l'exécutable, et l'identité de fichier ne sert qu'à
/// reconnaître un même fichier sous un autre chemin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessIdentity {
    pub pid: u32,
    /// Heure de création FILETIME (100 ns depuis 1601), brute.
    pub creation_filetime: u64,
    pub exe_path: String,
    pub exe_file: Option<(u32, u64)>,
    pub sid: String,
    pub session_id: u32,
}

/// Normalise un chemin Windows pour comparaison : préfixes
/// `\\?\` et `\\?\UNC\` retirés (forme UNC restaurée), barres
/// obliques converties, doublons d'antislash réduits (sauf le
/// double initial UNC), antislash final retiré, casse pliée.
/// Fonction pure, testée hors Windows.
pub fn normalize_windows_path(path: &str) -> String {
    let mut text = path.trim().replace('/', "\\");
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        text = format!(r"\\{rest}");
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        text = rest.to_string();
    }
    let unc = text.starts_with(r"\\");
    let mut out = String::with_capacity(text.len());
    let mut previous_backslash = false;
    for c in text.chars() {
        if c == '\\' {
            if previous_backslash {
                continue;
            }
            previous_backslash = true;
        } else {
            previous_backslash = false;
        }
        out.push(c);
    }
    if unc {
        out = format!(r"\{out}");
    }
    while out.len() > 3 && out.ends_with('\\') {
        out.pop();
    }
    // Segments `.` et `..` résolus lexicalement, sans jamais
    // remonter au-dessus de la racine (lecteur ou partage UNC).
    let root_len = if unc {
        // \\serveur\partage : les deux premiers segments sont la racine.
        let mut seen = 0;
        let mut len = out.len();
        for (index, c) in out.char_indices().skip(2) {
            if c == '\\' {
                seen += 1;
                if seen == 2 {
                    len = index;
                    break;
                }
            }
        }
        len
    } else if out.len() >= 2 && out.as_bytes()[1] == b':' {
        2
    } else {
        0
    };
    let (root, rest) = out.split_at(root_len);
    let mut segments: Vec<&str> = Vec::new();
    for segment in rest.split('\\') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    let mut normalized = root.to_string();
    for segment in segments {
        if !normalized.is_empty() && !normalized.ends_with('\\') {
            normalized.push('\\');
        }
        normalized.push_str(segment);
    }
    if normalized.is_empty() || normalized.ends_with(':') {
        normalized.push('\\');
    }
    normalized.to_lowercase()
}

/// Même exécutable ? Chemin normalisé identique, ou même
/// fichier (volume + index) derrière deux chemins.
pub fn same_exe_file(
    a_path: &str,
    a_file: Option<(u32, u64)>,
    b_path: &str,
    b_file: Option<(u32, u64)>,
) -> bool {
    if normalize_windows_path(a_path) == normalize_windows_path(b_path) {
        return true;
    }
    match (a_file, b_file) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// L'identité observée sur le handle est-elle celle attendue ?
/// Tous les champs doivent concorder : PID, création FILETIME,
/// exécutable, SID, session. Un seul écart = ce n'est pas (ou
/// plus) le processus visé : PID réutilisé, autre utilisateur,
/// autre copie. Fonction pure, testée.
pub fn identity_matches(expected: &ProcessIdentity, observed: &ProcessIdentity) -> bool {
    expected.pid == observed.pid
        && expected.creation_filetime == observed.creation_filetime
        && expected.sid == observed.sid
        && expected.session_id == observed.session_id
        && same_exe_file(
            &expected.exe_path,
            expected.exe_file,
            &observed.exe_path,
            observed.exe_file,
        )
}

/// Classification d'une autre instance candidate (même fichier
/// exe ou détentrice de la DLL Pandia) par rapport à
/// l'utilisateur et à la session de l'assistant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateClass {
    /// Même SID, même session : fermeture douce puis forcée
    /// vérifiée autorisée pendant la mise à jour.
    SameUserSession,
    /// Autre SID ou autre session : jamais tué, la mise à jour
    /// avorte proprement avant le remplacement.
    OtherUserOrSession,
}

pub fn classify_candidate(
    candidate: &ProcessIdentity,
    own_sid: &str,
    own_session_id: u32,
) -> CandidateClass {
    if candidate.sid == own_sid && candidate.session_id == own_session_id {
        CandidateClass::SameUserSession
    } else {
        CandidateClass::OtherUserOrSession
    }
}

/// Nom d'image « Pandia-like » : sert uniquement à décider
/// qu'un processus illisible est un bloqueur invérifiable
/// (plutôt qu'un processus système sans rapport). Jamais une
/// preuve d'identité, jamais un motif de fermeture à lui seul.
pub fn is_pandia_like_name(image_name: &str, target_name: &str) -> bool {
    image_name.eq_ignore_ascii_case(target_name)
        || image_name.eq_ignore_ascii_case("pandia-prototype.exe")
        || image_name.eq_ignore_ascii_case("Pandia.exe")
}

/// Arguments transmettant l'identité du parent à l'assistant,
/// ajoutés après les arguments historiques `--self-update
/// <pid> <repo> <cible>` : un assistant ancien les ignore
/// (transition), un assistant 0.4.7 les exige en faisceau
/// complet ou retombe sur l'identité relue sur le handle ouvert
/// avant le handshake.
pub fn identity_to_args(identity: &ProcessIdentity) -> Vec<String> {
    let mut args = vec![
        "--parent-created".to_string(),
        identity.creation_filetime.to_string(),
        "--parent-session".to_string(),
        identity.session_id.to_string(),
        "--parent-sid".to_string(),
        identity.sid.clone(),
        "--parent-exe".to_string(),
        identity.exe_path.clone(),
    ];
    if let Some((volume, index)) = identity.exe_file {
        args.push("--parent-file".to_string());
        args.push(format!("{volume}:{index}"));
    }
    args
}

/// Relit l'identité transmise. Faisceau incomplet, PID
/// incohérent ou valeurs absurdes : `None`, l'assistant se
/// rabattra sur le handle. Fonction pure, testée.
pub fn identity_from_args(args: &[String], pid: u32) -> Option<ProcessIdentity> {
    let value = |flag: &str| -> Option<&str> {
        let i = args.iter().position(|a| a == flag)?;
        args.get(i + 1).map(String::as_str)
    };
    let creation_filetime: u64 = value("--parent-created")?.parse().ok()?;
    if creation_filetime == 0 {
        return None;
    }
    let session_id: u32 = value("--parent-session")?.parse().ok()?;
    let sid = value("--parent-sid")?.trim().to_string();
    if !sid.starts_with("S-") || sid.len() < 8 {
        return None;
    }
    let exe_path = value("--parent-exe")?.trim().to_string();
    if exe_path.is_empty() {
        return None;
    }
    let exe_file = match value("--parent-file") {
        Some(text) => {
            let (volume, index) = text.split_once(':')?;
            Some((volume.parse().ok()?, index.parse().ok()?))
        }
        None => None,
    };
    Some(ProcessIdentity {
        pid,
        creation_filetime,
        exe_path,
        exe_file,
        sid,
        session_id,
    })
}

// --- Handle tenu sur un processus ---

/// Pourquoi l'ouverture vérifiée d'un processus a échoué.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// Le PID ne désigne plus le processus attendu (parti puis
    /// réutilisé, ou autre copie) : l'identité observée est
    /// jointe pour le journal. Ce n'est pas un échec de
    /// fermeture, c'est la preuve que le visé est déjà parti.
    IdentityMismatch(ProcessIdentity),
    /// Impossible d'ouvrir ou de lire l'identité : dans le
    /// doute, on ne tue rien.
    Unverifiable(String),
}

/// Processus tenu par handle : l'identité a été lue sur ce
/// handle à l'ouverture, elle est relue sur le même handle
/// avant toute terminaison. Le handle est fermé au `Drop`.
pub struct HeldProcess {
    identity: ProcessIdentity,
    #[cfg(windows)]
    handle: windows::Handle,
    #[cfg(windows)]
    can_terminate: bool,
}

impl HeldProcess {
    pub fn identity(&self) -> &ProcessIdentity {
        &self.identity
    }

    pub fn pid(&self) -> u32 {
        self.identity.pid
    }

    /// Vrai si le processus tourne encore (attente 0 sur le
    /// handle, aucune course de PID).
    pub fn is_alive(&self) -> bool {
        #[cfg(windows)]
        {
            !windows::wait_exited(self.handle, 0)
        }
        #[cfg(not(windows))]
        {
            std::process::Command::new("kill")
                .args(["-0", &self.identity.pid.to_string()])
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
        }
    }

    /// Attend la sortie, bornée. Vrai si le processus est parti.
    pub fn wait_exited(&self, timeout: Duration) -> bool {
        #[cfg(windows)]
        {
            windows::wait_exited(self.handle, timeout.as_millis().min(u32::MAX as u128) as u32)
        }
        #[cfg(not(windows))]
        {
            let deadline = std::time::Instant::now() + timeout;
            loop {
                if !self.is_alive() {
                    return true;
                }
                if std::time::Instant::now() >= deadline {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }

    /// Fermeture douce : `WM_CLOSE` aux fenêtres de premier
    /// niveau du processus, seulement s'il est vivant et que
    /// son identité relue sur le handle concorde encore à
    /// l'instant de l'envoi. Le lecteur y répond par sa
    /// fermeture normale (reprise sauvegardée, watchdog armé).
    /// Renvoie le nombre de fenêtres averties.
    pub fn request_gentle_close(&self) -> usize {
        #[cfg(windows)]
        {
            if !self.is_alive() || !self.identity_still_matches() {
                return 0;
            }
            windows::post_close_to_pid_windows(self.identity.pid)
        }
        #[cfg(not(windows))]
        {
            0
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn identity_still_matches(&self) -> bool {
        #[cfg(windows)]
        {
            windows::identity_of_handle(self.handle, self.identity.pid)
                .map(|observed| identity_matches(&self.identity, &observed))
                .unwrap_or(false)
        }
        #[cfg(not(windows))]
        {
            true
        }
    }

    /// Terminaison forcée vérifiée : identité relue sur le
    /// handle tenu (ou sur un handle rouvert avec droit de
    /// terminaison et identité revérifiée en faisceau complet),
    /// `TerminateProcess` sur ce handle, attente bornée de la
    /// sortie. Vrai seulement si le processus est parti.
    /// Identité divergente ou invérifiable : on ne tire pas.
    pub fn terminate_and_wait(&self, timeout: Duration) -> bool {
        if self.wait_exited(Duration::ZERO) {
            return true;
        }
        #[cfg(windows)]
        {
            if self.can_terminate {
                if !self.identity_still_matches() {
                    return false;
                }
                if !windows::terminate(self.handle) {
                    return self.wait_exited(timeout);
                }
            } else {
                // Handle d'énumération sans droit de terminaison :
                // rouvrir, mais ne tirer que si l'identité relue
                // sur le nouveau handle est exactement celle tenue.
                match open_verified(self.identity.pid, Some(&self.identity), true) {
                    Ok(reopened) => {
                        if !windows::terminate(reopened.handle) {
                            return reopened.wait_exited(timeout);
                        }
                        return reopened.wait_exited(timeout);
                    }
                    Err(_) => return false,
                }
            }
            self.wait_exited(timeout)
        }
        #[cfg(not(windows))]
        {
            let _ = std::process::Command::new("kill")
                .args(["-9", &self.identity.pid.to_string()])
                .output();
            self.wait_exited(timeout)
        }
    }

    /// Fermeture graduée complète d'une autre instance :
    /// douce (`WM_CLOSE`), grâce bornée, puis forcée vérifiée.
    /// Vrai si le processus est parti.
    pub fn close_graduated(&self, gentle_grace: Duration, force_wait: Duration) -> bool {
        if self.wait_exited(Duration::ZERO) {
            return true;
        }
        self.request_gentle_close();
        if self.wait_exited(gentle_grace) {
            return true;
        }
        self.terminate_and_wait(force_wait)
    }
}

#[cfg(windows)]
impl Drop for HeldProcess {
    fn drop(&mut self) {
        windows::close_handle(self.handle);
    }
}

/// Ouvre un handle sur `pid` et lit son identité sur ce handle.
/// Si `expected` est fourni, l'identité observée doit concorder
/// en faisceau complet, sinon `IdentityMismatch` (le visé est
/// parti, le PID a été réutilisé : ne jamais tuer le nouveau
/// propriétaire). `want_terminate` demande le droit
/// `PROCESS_TERMINATE` dès l'ouverture (parent de la mise à
/// jour) ; l'énumération ouvre en lecture seule.
pub fn open_verified(
    pid: u32,
    expected: Option<&ProcessIdentity>,
    want_terminate: bool,
) -> Result<HeldProcess, OpenError> {
    #[cfg(windows)]
    {
        windows::open_verified(pid, expected, want_terminate)
    }
    #[cfg(not(windows))]
    {
        let _ = want_terminate;
        match expected {
            Some(identity) if identity.pid == pid => Ok(HeldProcess {
                identity: identity.clone(),
            }),
            Some(_) => Err(OpenError::Unverifiable(
                "identité incohérente hors Windows".into(),
            )),
            None => Err(OpenError::Unverifiable(
                "identité de processus indisponible hors Windows".into(),
            )),
        }
    }
}

/// Identité du processus courant, pour la transmettre à
/// l'assistant. `None` hors Windows ou si illisible : le parent
/// lance quand même l'assistant, qui relira l'identité sur le
/// handle ouvert avant le handshake.
pub fn current_identity() -> Option<ProcessIdentity> {
    #[cfg(windows)]
    {
        let pid = windows::current_pid();
        open_verified(pid, None, false)
            .ok()
            .map(|held| held.identity().clone())
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Vrai si ce PID désigne un processus vivant, sans aucune
/// prétention d'identité : réservé aux preuves où le PID vient
/// d'un canal déjà authentifié (preuve prête avec nonce,
/// handle enfant), jamais pour décider de tuer.
pub fn pid_alive(pid: u32) -> bool {
    #[cfg(windows)]
    {
        match windows::open_for_wait(pid) {
            Some(handle) => {
                let exited = windows::wait_exited(handle, 0);
                windows::close_handle(handle);
                !exited
            }
            // Ouverture refusée : le processus existe peut-être
            // (autre utilisateur, protégé). Supposer vivant plutôt
            // que conclure à tort qu'il est parti.
            None => windows::pid_exists(pid),
        }
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

// --- Énumération des anciennes instances ---

/// Résultat de l'énumération des instances qui tiennent le
/// même fichier exe que la cible ou une DLL Pandia.
pub struct CandidateReport {
    /// Même SID, même session : à fermer en gradué.
    pub closable: Vec<HeldProcess>,
    /// Autre SID ou autre session : jamais tuées, bloqueuses.
    pub other_session: Vec<ProcessIdentity>,
    /// Pandia-like mais illisibles : bloqueuses invérifiables.
    pub unverifiable: Vec<String>,
}

impl CandidateReport {
    pub fn is_clear(&self) -> bool {
        self.closable.is_empty() && self.other_session.is_empty() && self.unverifiable.is_empty()
    }

    pub fn has_blockers(&self) -> bool {
        !self.other_session.is_empty() || !self.unverifiable.is_empty()
    }
}

/// Énumère les processus qui exécutent le même fichier que
/// `target_exe` ou qui ont chargé une des DLL `dlls` (même
/// chemin ou même fichier), hors `exclude_pids` (assistant,
/// parent déjà traité). Classification par SID + session de
/// l'assistant. Un processus système illisible au nom sans
/// rapport est ignoré ; un Pandia-like illisible est un
/// bloqueur invérifiable, car il pourrait être le zombie qui
/// verrouille l'exe ou la DLL.
pub fn enumerate_candidates(
    target_exe: &Path,
    dlls: &[PathBuf],
    exclude_pids: &[u32],
) -> CandidateReport {
    #[cfg(windows)]
    {
        windows::enumerate_candidates(target_exe, dlls, exclude_pids)
    }
    #[cfg(not(windows))]
    {
        let _ = (target_exe, dlls, exclude_pids);
        CandidateReport {
            closable: Vec::new(),
            other_session: Vec::new(),
            unverifiable: Vec::new(),
        }
    }
}

// --- Instance unique du lecteur ---

/// Garde d'instance unique : le mutex `Local\` (namespace de la
/// session) est tenu pendant toute la vie du lecteur et libéré
/// par Windows à la sortie, même forcée. L'assistant de mise à
/// jour ne le prend jamais.
pub struct SingleInstanceGuard {
    #[cfg(windows)]
    handle: Option<windows::Handle>,
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            windows::close_handle(handle);
        }
    }
}

pub enum SingleInstance {
    /// Première instance : garder la garde jusqu'à la fin.
    Acquired(SingleInstanceGuard),
    /// Un lecteur tourne déjà dans cette session : sortir
    /// proprement après avoir transmis la demande d'ouverture.
    AlreadyRunning,
    /// Mutex invérifiable : ne pas empêcher le lecteur de
    /// démarrer pour autant, journaliser côté appelant.
    Unverifiable(String),
}

pub const SINGLE_INSTANCE_MUTEX: &str = r"Local\Pandia.Player.SingleInstance.v1";

pub fn acquire_single_instance() -> SingleInstance {
    #[cfg(windows)]
    {
        windows::acquire_single_instance()
    }
    #[cfg(not(windows))]
    {
        SingleInstance::Acquired(SingleInstanceGuard {})
    }
}

/// Fichier de transmission du second lancement vers le lecteur
/// déjà ouvert : le chemin du film demandé, rien d'autre. Le
/// lecteur le relève sur son tick et l'efface. Dossier
/// temporaire de l'utilisateur, comme le journal de mise à jour.
pub fn open_request_path() -> PathBuf {
    std::env::temp_dir().join("pandia-open-request.txt")
}

/// Contenu d'une demande d'ouverture : PID émetteur puis chemin.
/// Fonction pure, testée.
pub fn format_open_request(pid: u32, path: &str) -> String {
    format!("{pid}\n{path}\n")
}

pub fn parse_open_request(content: &str) -> Option<String> {
    let mut lines = content.lines();
    let _pid: u32 = lines.next()?.trim().parse().ok()?;
    let path = lines.next()?.trim().to_string();
    (!path.is_empty()).then_some(path)
}

/// Écrit la demande de façon atomique (temporaire + renommage).
pub fn write_open_request(path: &str) {
    let target = open_request_path();
    let tmp = target.with_extension(format!("txt.{}", std::process::id()));
    if std::fs::write(&tmp, format_open_request(std::process::id(), path)).is_ok() {
        let _ = std::fs::remove_file(&target);
        let _ = std::fs::rename(&tmp, &target);
    }
}

/// Relève et efface la demande en attente, s'il y en a une.
pub fn take_open_request() -> Option<String> {
    let target = open_request_path();
    let content = std::fs::read_to_string(&target).ok()?;
    let _ = std::fs::remove_file(&target);
    parse_open_request(&content)
}

// --- Watchdog de sortie ---

static WATCHDOG_ARMED: AtomicBool = AtomicBool::new(false);

/// Termine le processus courant sans passer par la sortie
/// normale : `TerminateProcess` sur soi-même ne déclenche ni
/// détachement de DLL (libmpv, GPU) ni destructeurs, c'est le
/// filet contre la fenêtre cachée zombie coincée dans
/// `ExitProcess`. Repli `exit(0)` si l'appel échoue, ce qui ne
/// devrait pas arriver sur son propre processus.
pub fn terminate_self() -> ! {
    #[cfg(windows)]
    {
        windows::terminate_self();
    }
    std::process::exit(0)
}

/// Arme le watchdog de fermeture, une seule fois : si le
/// processus est toujours là après `delay`, `on_fire` est
/// appelé (journal) puis le processus se termine lui-même.
/// À armer après sauvegarde de la reprise, dès que la fermeture
/// est décidée (croix, handshake de mise à jour) : la sortie
/// normale a le délai pour se faire, le zombie n'a pas le choix.
pub fn arm_exit_watchdog(delay: Duration, on_fire: impl FnOnce() + Send + 'static) {
    if WATCHDOG_ARMED.swap(true, Ordering::AcqRel) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(delay);
        on_fire();
        terminate_self();
    });
}

// --- FFI Windows ---

#[cfg(windows)]
mod windows {
    use super::*;
    use std::ffi::c_void;

    pub type Handle = *mut c_void;

    const PROCESS_TERMINATE: u32 = 0x0001;
    const PROCESS_VM_READ: u32 = 0x0010;
    const PROCESS_QUERY_INFORMATION: u32 = 0x0400;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER_CLASS: u32 = 1;
    const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
    const WAIT_OBJECT_0: u32 = 0;
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const WM_CLOSE: u32 = 0x0010;
    const LIST_MODULES_ALL: u32 = 0x03;
    const INVALID_HANDLE: isize = -1;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    impl FileTime {
        fn to_u64(self) -> u64 {
            ((self.high as u64) << 32) | self.low as u64
        }
    }

    #[repr(C)]
    struct ProcessEntry32W {
        size: u32,
        usage: u32,
        pid: u32,
        default_heap_id: usize,
        module_id: u32,
        threads: u32,
        parent_pid: u32,
        pri_class_base: i32,
        flags: u32,
        exe_file: [u16; 260],
    }

    #[repr(C)]
    struct ByHandleFileInformation {
        file_attributes: u32,
        creation_time: FileTime,
        last_access_time: FileTime,
        last_write_time: FileTime,
        volume_serial_number: u32,
        file_size_high: u32,
        file_size_low: u32,
        number_of_links: u32,
        file_index_high: u32,
        file_index_low: u32,
    }

    #[repr(C)]
    struct TokenUser {
        sid: *mut c_void,
        attributes: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        fn CloseHandle(handle: Handle) -> i32;
        fn GetProcessTimes(
            handle: Handle,
            creation: *mut FileTime,
            exit: *mut FileTime,
            kernel: *mut FileTime,
            user: *mut FileTime,
        ) -> i32;
        fn QueryFullProcessImageNameW(
            handle: Handle,
            flags: u32,
            buffer: *mut u16,
            size: *mut u32,
        ) -> i32;
        fn ProcessIdToSessionId(pid: u32, session_id: *mut u32) -> i32;
        fn TerminateProcess(handle: Handle, exit_code: u32) -> i32;
        fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
        fn GetCurrentProcess() -> Handle;
        fn GetCurrentProcessId() -> u32;
        fn GetLastError() -> u32;
        fn CreateMutexW(attributes: *mut c_void, initial_owner: i32, name: *const u16) -> Handle;
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> Handle;
        fn Process32FirstW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
        fn Process32NextW(snapshot: Handle, entry: *mut ProcessEntry32W) -> i32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            attributes: *mut c_void,
            disposition: u32,
            flags: u32,
            template: Handle,
        ) -> Handle;
        fn GetFileInformationByHandle(
            handle: Handle,
            information: *mut ByHandleFileInformation,
        ) -> i32;
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn OpenProcessToken(handle: Handle, access: u32, token: *mut Handle) -> i32;
        fn GetTokenInformation(
            token: Handle,
            class: u32,
            information: *mut c_void,
            length: u32,
            return_length: *mut u32,
        ) -> i32;
        fn ConvertSidToStringSidW(sid: *mut c_void, string_sid: *mut *mut u16) -> i32;
    }

    #[link(name = "psapi")]
    extern "system" {
        fn EnumProcessModulesEx(
            handle: Handle,
            modules: *mut Handle,
            size: u32,
            needed: *mut u32,
            filter_flag: u32,
        ) -> i32;
        fn GetModuleFileNameExW(
            handle: Handle,
            module: Handle,
            filename: *mut u16,
            size: u32,
        ) -> u32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(
            callback: extern "system" fn(Handle, isize) -> i32,
            parameter: isize,
        ) -> i32;
        fn GetWindowThreadProcessId(window: Handle, pid: *mut u32) -> u32;
        fn PostMessageW(window: Handle, message: u32, w_param: usize, l_param: isize) -> i32;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn from_wide(buffer: &[u16]) -> String {
        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end])
    }

    fn valid(handle: Handle) -> bool {
        !handle.is_null() && handle as isize != INVALID_HANDLE
    }

    /// Garde RAII d'un handle d'énumération : fermé au Drop,
    /// sauf transfert explicite vers `HeldProcess`. Aucune
    /// fuite même en cas de panique dans l'énumération.
    struct HandleGuard(Option<Handle>);

    impl HandleGuard {
        fn get(&self) -> Handle {
            self.0.unwrap_or(std::ptr::null_mut())
        }
        fn take(&mut self) -> Handle {
            self.0.take().unwrap_or(std::ptr::null_mut())
        }
    }

    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if let Some(handle) = self.0.take() {
                close_handle(handle);
            }
        }
    }

    pub fn close_handle(handle: Handle) {
        if valid(handle) {
            unsafe { CloseHandle(handle) };
        }
    }

    pub fn current_pid() -> u32 {
        unsafe { GetCurrentProcessId() }
    }

    pub fn wait_exited(handle: Handle, milliseconds: u32) -> bool {
        unsafe { WaitForSingleObject(handle, milliseconds) == WAIT_OBJECT_0 }
    }

    pub fn terminate(handle: Handle) -> bool {
        unsafe { TerminateProcess(handle, 1) != 0 }
    }

    pub fn terminate_self() {
        unsafe {
            TerminateProcess(GetCurrentProcess(), 0);
        }
    }

    pub fn open_for_wait(pid: u32) -> Option<Handle> {
        let handle = unsafe { OpenProcess(SYNCHRONIZE, 0, pid) };
        valid(handle).then_some(handle)
    }

    /// Le PID existe-t-il dans l'instantané des processus ?
    /// Repli quand l'ouverture est refusée (processus protégé ou
    /// d'un autre utilisateur) : existence, pas identité.
    pub fn pid_exists(pid: u32) -> bool {
        snapshot_processes()
            .map(|entries| entries.iter().any(|(entry_pid, _)| *entry_pid == pid))
            .unwrap_or(true)
    }

    fn creation_filetime(handle: Handle) -> Option<u64> {
        let mut creation = FileTime::default();
        let mut exit = FileTime::default();
        let mut kernel = FileTime::default();
        let mut user = FileTime::default();
        let ok = unsafe {
            GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user)
        };
        (ok != 0 && creation.to_u64() != 0).then(|| creation.to_u64())
    }

    fn image_path(handle: Handle) -> Option<String> {
        let mut buffer = vec![0u16; 1024];
        let mut size = buffer.len() as u32;
        let ok = unsafe {
            QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut size)
        };
        if ok == 0 {
            return None;
        }
        buffer.truncate(size as usize);
        let path = from_wide(&buffer);
        (!path.is_empty()).then_some(path)
    }

    fn session_id(pid: u32) -> Option<u32> {
        let mut session = 0u32;
        let ok = unsafe { ProcessIdToSessionId(pid, &mut session) };
        (ok != 0).then_some(session)
    }

    fn sid_of_process(handle: Handle) -> Option<String> {
        let mut token: Handle = std::ptr::null_mut();
        if unsafe { OpenProcessToken(handle, TOKEN_QUERY, &mut token) } == 0 || !valid(token) {
            return None;
        }
        let result = (|| {
            let mut needed = 0u32;
            unsafe {
                GetTokenInformation(
                    token,
                    TOKEN_USER_CLASS,
                    std::ptr::null_mut(),
                    0,
                    &mut needed,
                )
            };
            if needed == 0 {
                return None;
            }
            // Tampon aligné pointeur : TokenUser commence par un
            // pointeur SID, un Vec<u8> pourrait être mal aligné.
            let mut buffer = vec![0usize; (needed as usize).div_ceil(8)];
            let ok = unsafe {
                GetTokenInformation(
                    token,
                    TOKEN_USER_CLASS,
                    buffer.as_mut_ptr() as *mut c_void,
                    needed,
                    &mut needed,
                )
            };
            if ok == 0 {
                return None;
            }
            let user = unsafe { &*(buffer.as_ptr() as *const TokenUser) };
            let mut string_sid: *mut u16 = std::ptr::null_mut();
            if unsafe { ConvertSidToStringSidW(user.sid, &mut string_sid) } == 0
                || string_sid.is_null()
            {
                return None;
            }
            let mut length = 0usize;
            while unsafe { *string_sid.add(length) } != 0 {
                length += 1;
            }
            let sid = String::from_utf16_lossy(unsafe {
                std::slice::from_raw_parts(string_sid, length)
            });
            unsafe { LocalFree(string_sid as *mut c_void) };
            (!sid.is_empty()).then_some(sid)
        })();
        close_handle(token);
        result
    }

    /// Identité de fichier (volume + index) du fichier désigné
    /// par ce chemin, si lisible. Accès 0 : métadonnées
    /// seulement, partage total, aucun verrou posé.
    pub fn file_identity(path: &str) -> Option<(u32, u64)> {
        const FILE_SHARE_ALL: u32 = 0x0000_0007;
        const OPEN_EXISTING: u32 = 3;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        let name = wide(path);
        let handle = unsafe {
            CreateFileW(
                name.as_ptr(),
                0,
                FILE_SHARE_ALL,
                std::ptr::null_mut(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                std::ptr::null_mut(),
            )
        };
        if !valid(handle) {
            return None;
        }
        let mut information = ByHandleFileInformation {
            file_attributes: 0,
            creation_time: FileTime::default(),
            last_access_time: FileTime::default(),
            last_write_time: FileTime::default(),
            volume_serial_number: 0,
            file_size_high: 0,
            file_size_low: 0,
            number_of_links: 0,
            file_index_high: 0,
            file_index_low: 0,
        };
        let ok = unsafe { GetFileInformationByHandle(handle, &mut information) };
        close_handle(handle);
        (ok != 0).then(|| {
            (
                information.volume_serial_number,
                ((information.file_index_high as u64) << 32)
                    | information.file_index_low as u64,
            )
        })
    }

    /// Identité complète lue sur un handle déjà ouvert.
    pub fn identity_of_handle(handle: Handle, pid: u32) -> Option<ProcessIdentity> {
        let exe_path = image_path(handle)?;
        Some(ProcessIdentity {
            pid,
            creation_filetime: creation_filetime(handle)?,
            exe_file: file_identity(&exe_path),
            exe_path,
            sid: sid_of_process(handle)?,
            session_id: session_id(pid)?,
        })
    }

    fn open_once(
        pid: u32,
        access: u32,
        expected: Option<&ProcessIdentity>,
    ) -> Result<(Handle, ProcessIdentity), OpenError> {
        let handle = unsafe { OpenProcess(access, 0, pid) };
        if !valid(handle) {
            let error = unsafe { GetLastError() };
            return Err(OpenError::Unverifiable(format!(
                "OpenProcess pid {pid} refusé (erreur Windows {error})"
            )));
        }
        let guard = HandleGuard(Some(handle));
        let identity = match identity_of_handle(guard.get(), pid) {
            Some(identity) => identity,
            None => {
                return Err(OpenError::Unverifiable(format!(
                    "identité du pid {pid} illisible sur le handle"
                )));
            }
        };
        if let Some(expected) = expected {
            if !identity_matches(expected, &identity) {
                return Err(OpenError::IdentityMismatch(identity));
            }
        }
        let mut guard = guard;
        Ok((guard.take(), identity))
    }

    pub fn open_verified(
        pid: u32,
        expected: Option<&ProcessIdentity>,
        want_terminate: bool,
    ) -> Result<HeldProcess, OpenError> {
        if pid == 0 {
            return Err(OpenError::Unverifiable("PID 0 refusé".into()));
        }
        // PROCESS_QUERY_INFORMATION, pas seulement la version
        // limitée : OpenProcessToken (SID) l'exige. Même
        // utilisateur, il est accordé ; autre utilisateur, le
        // refus devient « invérifiable », jamais un tir.
        // Ouverture en deux temps si le droit de terminaison est
        // demandé (relecture IA) : d'abord lecture seule et
        // identité vérifiée, ensuite seulement réouverture avec
        // PROCESS_TERMINATE et identité revérifiée en faisceau
        // complet contre la première lecture. On ne tient jamais
        // un droit de tir sur un processus non identifié.
        let query_access = PROCESS_QUERY_INFORMATION | SYNCHRONIZE;
        let (handle, identity) = open_once(pid, query_access, expected)?;
        if !want_terminate {
            return Ok(HeldProcess {
                identity,
                handle,
                can_terminate: false,
            });
        }
        close_handle(handle);
        let (handle, identity) =
            open_once(pid, query_access | PROCESS_TERMINATE, Some(&identity))?;
        Ok(HeldProcess {
            identity,
            handle,
            can_terminate: true,
        })
    }

    fn snapshot_processes() -> Option<Vec<(u32, String)>> {
        let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if !valid(snapshot) {
            return None;
        }
        let mut entries = Vec::new();
        let mut entry = ProcessEntry32W {
            size: std::mem::size_of::<ProcessEntry32W>() as u32,
            usage: 0,
            pid: 0,
            default_heap_id: 0,
            module_id: 0,
            threads: 0,
            parent_pid: 0,
            pri_class_base: 0,
            flags: 0,
            exe_file: [0; 260],
        };
        let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) };
        while ok != 0 {
            entries.push((entry.pid, from_wide(&entry.exe_file)));
            entry.size = std::mem::size_of::<ProcessEntry32W>() as u32;
            ok = unsafe { Process32NextW(snapshot, &mut entry) };
        }
        close_handle(snapshot);
        Some(entries)
    }

    /// Chemins des modules chargés par ce processus, si
    /// énumérables (droit de lecture mémoire requis).
    fn module_paths(handle: Handle) -> Option<Vec<String>> {
        let mut modules: Vec<Handle> = vec![std::ptr::null_mut(); 256];
        let mut needed = 0u32;
        let mut ok = unsafe {
            EnumProcessModulesEx(
                handle,
                modules.as_mut_ptr(),
                (modules.len() * std::mem::size_of::<Handle>()) as u32,
                &mut needed,
                LIST_MODULES_ALL,
            )
        };
        if ok == 0 {
            return None;
        }
        let count = (needed as usize) / std::mem::size_of::<Handle>();
        if count > modules.len() {
            modules.resize(count, std::ptr::null_mut());
            ok = unsafe {
                EnumProcessModulesEx(
                    handle,
                    modules.as_mut_ptr(),
                    (modules.len() * std::mem::size_of::<Handle>()) as u32,
                    &mut needed,
                    LIST_MODULES_ALL,
                )
            };
            if ok == 0 {
                return None;
            }
        }
        let count = ((needed as usize) / std::mem::size_of::<Handle>()).min(modules.len());
        let mut paths = Vec::with_capacity(count);
        for module in &modules[..count] {
            let mut buffer = vec![0u16; 1024];
            let length = unsafe {
                GetModuleFileNameExW(handle, *module, buffer.as_mut_ptr(), buffer.len() as u32)
            };
            if length > 0 {
                buffer.truncate(length as usize);
                paths.push(from_wide(&buffer));
            }
        }
        Some(paths)
    }

    struct CloseWindows {
        pid: u32,
        posted: usize,
    }

    extern "system" fn close_window_callback(window: Handle, parameter: isize) -> i32 {
        let state = unsafe { &mut *(parameter as *mut CloseWindows) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(window, &mut pid) };
        if pid == state.pid
            && unsafe { PostMessageW(window, WM_CLOSE, 0, 0) } != 0
        {
            state.posted += 1;
        }
        1
    }

    pub fn post_close_to_pid_windows(pid: u32) -> usize {
        let mut state = CloseWindows { pid, posted: 0 };
        unsafe {
            EnumWindows(
                close_window_callback,
                &mut state as *mut CloseWindows as isize,
            )
        };
        state.posted
    }

    pub fn enumerate_candidates(
        target_exe: &Path,
        dlls: &[PathBuf],
        exclude_pids: &[u32],
    ) -> CandidateReport {
        let mut report = CandidateReport {
            closable: Vec::new(),
            other_session: Vec::new(),
            unverifiable: Vec::new(),
        };
        let Some(own) = current_identity() else {
            report.unverifiable.push(
                "identité de l'assistant illisible : énumération impossible".into(),
            );
            return report;
        };
        let Some(entries) = snapshot_processes() else {
            report
                .unverifiable
                .push("instantané des processus impossible".into());
            return report;
        };
        let target_path = target_exe.to_string_lossy().into_owned();
        let target_name = target_exe
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let target_file = file_identity(&target_path);
        let dll_files: Vec<(String, Option<(u32, u64)>)> = dlls
            .iter()
            .map(|dll| {
                let path = dll.to_string_lossy().into_owned();
                let file = file_identity(&path);
                (path, file)
            })
            .collect();
        for (pid, image_name) in entries {
            if pid <= 4 || exclude_pids.contains(&pid) {
                continue;
            }
            let pandia_like = is_pandia_like_name(&image_name, &target_name);
            // Ouverture lecture + modules d'abord ; repli lecture
            // limitée seule si la lecture mémoire est refusée.
            let mut handle = unsafe {
                OpenProcess(
                    PROCESS_QUERY_INFORMATION | PROCESS_VM_READ | SYNCHRONIZE,
                    0,
                    pid,
                )
            };
            let mut modules_readable = valid(handle);
            if !modules_readable {
                handle = unsafe {
                    OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, 0, pid)
                };
            }
            if !valid(handle) {
                if pandia_like {
                    report.unverifiable.push(format!(
                        "pid {pid} ({image_name}) illisible : ouverture refusée"
                    ));
                }
                continue;
            }
            let mut guard = HandleGuard(Some(handle));
            let handle = guard.get();
            let identity = identity_of_handle(handle, pid);
            let Some(identity) = identity else {
                if pandia_like {
                    report.unverifiable.push(format!(
                        "pid {pid} ({image_name}) illisible : identité incomplète"
                    ));
                }
                close_handle(handle);
                continue;
            };
            let same_exe = same_exe_file(
                &identity.exe_path,
                identity.exe_file,
                &target_path,
                target_file,
            );
            let mut holds_dll = false;
            let mut modules_checked = false;
            if modules_readable {
                match module_paths(handle) {
                    Some(paths) => {
                        modules_checked = true;
                        holds_dll = paths.iter().any(|module| {
                            dll_files.iter().any(|(dll_path, dll_file)| {
                                // Chemin d'abord ; identité de
                                // fichier seulement si le nom
                                // concorde (pas d'ouverture de
                                // chaque module de chaque processus).
                                if normalize_windows_path(module)
                                    == normalize_windows_path(dll_path)
                                {
                                    return true;
                                }
                                let module_name = module.rsplit('\\').next().unwrap_or("");
                                let dll_name = dll_path.rsplit('\\').next().unwrap_or("");
                                module_name.eq_ignore_ascii_case(dll_name)
                                    && same_exe_file(
                                        module,
                                        file_identity(module),
                                        dll_path,
                                        *dll_file,
                                    )
                            })
                        });
                    }
                    None => modules_readable = false,
                }
            }
            if !same_exe && !holds_dll {
                // Pandia-like dont on n'a pas pu vérifier les
                // modules : il pourrait tenir la DLL, bloqueur
                // invérifiable plutôt qu'ignoré en silence.
                if pandia_like && !modules_checked {
                    report.unverifiable.push(format!(
                        "pid {pid} ({}) : modules illisibles, détention de la DLL invérifiable",
                        identity.exe_path
                    ));
                }
                continue;
            }
            match classify_candidate(&identity, &own.sid, own.session_id) {
                CandidateClass::SameUserSession => {
                    report.closable.push(HeldProcess {
                        identity,
                        handle: guard.take(),
                        can_terminate: false,
                    });
                }
                CandidateClass::OtherUserOrSession => {
                    report.other_session.push(identity);
                }
            }
        }
        report
    }

    pub fn acquire_single_instance() -> SingleInstance {
        let name = wide(SINGLE_INSTANCE_MUTEX);
        let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr()) };
        if !valid(handle) {
            let error = unsafe { GetLastError() };
            return SingleInstance::Unverifiable(format!(
                "mutex d'instance unique impossible (erreur Windows {error})"
            ));
        }
        // GetLastError juste après CreateMutexW : ERROR_ALREADY_EXISTS
        // signifie qu'un lecteur tient déjà ce mutex dans la session.
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            close_handle(handle);
            return SingleInstance::AlreadyRunning;
        }
        SingleInstance::Acquired(SingleInstanceGuard {
            handle: Some(handle),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity() -> ProcessIdentity {
        ProcessIdentity {
            pid: 4242,
            creation_filetime: 133_800_000_000_000_000,
            exe_path: r"D:\dev\Pandia\rust\target\release\pandia-prototype.exe".into(),
            exe_file: Some((0x1234_5678, 987_654)),
            sid: "S-1-5-21-1000-2000-3000-1001".into(),
            session_id: 1,
        }
    }

    #[test]
    fn normalisation_chemins_windows() {
        assert_eq!(
            normalize_windows_path(r"\\?\D:\Dev\Pandia\Pandia.exe"),
            r"d:\dev\pandia\pandia.exe"
        );
        assert_eq!(
            normalize_windows_path(r"\\?\UNC\serveur\partage\Pandia.exe"),
            r"\\serveur\partage\pandia.exe"
        );
        assert_eq!(
            normalize_windows_path("D:/dev//Pandia/./../Pandia.exe"),
            r"d:\dev\pandia.exe"
        );
        assert_eq!(
            normalize_windows_path(r"\\serveur\partage\dossier\..\Pandia.exe"),
            r"\\serveur\partage\pandia.exe"
        );
        assert_eq!(normalize_windows_path(r"D:\dev\Pandia\"), r"d:\dev\pandia");
        assert_eq!(normalize_windows_path(r"D:\"), r"d:\");
    }

    #[test]
    fn meme_exe_par_chemin_ou_par_fichier() {
        let a = identity();
        // Même chemin, casse et préfixe différents.
        assert!(same_exe_file(
            &a.exe_path,
            a.exe_file,
            r"\\?\d:\DEV\pandia\rust\target\release\PANDIA-PROTOTYPE.EXE",
            None,
        ));
        // Autre chemin, même fichier (lien dur).
        assert!(same_exe_file(
            &a.exe_path,
            a.exe_file,
            r"E:\copie\pandia.exe",
            a.exe_file,
        ));
        // Même nom, autre dossier, autre fichier : pas le même.
        assert!(!same_exe_file(
            &a.exe_path,
            a.exe_file,
            r"E:\autre\pandia-prototype.exe",
            Some((0x1234_5678, 111)),
        ));
        // Autre chemin et fichier inconnu : non prouvé.
        assert!(!same_exe_file(
            &a.exe_path,
            a.exe_file,
            r"E:\autre\pandia-prototype.exe",
            None,
        ));
    }

    #[test]
    fn identite_faisceau_complet_exige() {
        let expected = identity();
        assert!(identity_matches(&expected, &identity()));
        // PID réutilisé : heure de création différente.
        let mut reused = identity();
        reused.creation_filetime += 1;
        assert!(!identity_matches(&expected, &reused));
        // Autre utilisateur, même exe, même PID recréé.
        let mut other_user = identity();
        other_user.sid = "S-1-5-21-1000-2000-3000-1002".into();
        assert!(!identity_matches(&expected, &other_user));
        // Autre session.
        let mut other_session = identity();
        other_session.session_id = 2;
        assert!(!identity_matches(&expected, &other_session));
        // Autre copie de l'exécutable.
        let mut other_copy = identity();
        other_copy.exe_path = r"E:\autre\pandia-prototype.exe".into();
        other_copy.exe_file = Some((0x9999, 1));
        assert!(!identity_matches(&expected, &other_copy));
        // Exe remplacé au même chemin pendant que le processus
        // vit : le chemin concorde, l'identité de fichier lue sur
        // le chemin diffère, le processus reste le bon.
        let mut replaced = identity();
        replaced.exe_file = Some((0x1234_5678, 555));
        assert!(identity_matches(&expected, &replaced));
    }

    #[test]
    fn classification_autre_utilisateur_jamais_fermable() {
        let candidate = identity();
        assert_eq!(
            classify_candidate(&candidate, &candidate.sid, candidate.session_id),
            CandidateClass::SameUserSession
        );
        assert_eq!(
            classify_candidate(&candidate, "S-1-5-21-9-9-9-1002", candidate.session_id),
            CandidateClass::OtherUserOrSession
        );
        assert_eq!(
            classify_candidate(&candidate, &candidate.sid, candidate.session_id + 1),
            CandidateClass::OtherUserOrSession
        );
    }

    #[test]
    fn nom_pandia_like_ne_prouve_rien_mais_bloque_si_illisible() {
        assert!(is_pandia_like_name("Pandia.exe", "Pandia.exe"));
        assert!(is_pandia_like_name("pandia-prototype.exe", "Pandia.exe"));
        assert!(!is_pandia_like_name("pandia-updater-4242.exe", "Pandia.exe"));
        assert!(!is_pandia_like_name("explorer.exe", "Pandia.exe"));
    }

    #[test]
    fn identite_transmise_par_arguments_aller_retour() {
        let expected = identity();
        let args = identity_to_args(&expected);
        assert_eq!(identity_from_args(&args, expected.pid), Some(expected));
        // Faisceau incomplet : refusé, repli handle.
        assert_eq!(identity_from_args(&args[..4], 4242), None);
        // SID absurde : refusé.
        let mut bad = identity_to_args(&identity());
        let sid_index = bad.iter().position(|a| a == "--parent-sid").unwrap();
        bad[sid_index + 1] = "pas-un-sid".into();
        assert_eq!(identity_from_args(&bad, 4242), None);
        // Sans identité de fichier : accepté, le chemin tranche.
        let mut no_file = identity();
        no_file.exe_file = None;
        assert_eq!(
            identity_from_args(&identity_to_args(&no_file), no_file.pid),
            Some(no_file)
        );
    }

    #[test]
    fn demande_ouverture_second_lancement() {
        let content = format_open_request(4242, r"D:\films\Clayface 2026.mkv");
        assert_eq!(
            parse_open_request(&content).as_deref(),
            Some(r"D:\films\Clayface 2026.mkv")
        );
        assert_eq!(parse_open_request(""), None);
        assert_eq!(parse_open_request("4242\n"), None);
        assert_eq!(parse_open_request("pas-un-pid\nD:\\film.mkv\n"), None);
    }
}
