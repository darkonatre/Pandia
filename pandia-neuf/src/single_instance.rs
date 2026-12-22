//! Instance unique Windows façon IINA : une seconde
//! invocation (double-clic, « Ouvrir avec », raccourci)
//! transmet ses fichiers/adresses à l'instance déjà ouverte
//! puis quitte sans fenêtre ; sans fichier, elle lui demande
//! seulement de revenir au premier plan. La logique pure
//! (mutex, canal, protocole) vient de `install.rs` ; ce
//! module la branche sur Windows par FFI chargé
//! dynamiquement (`kernel32`/`advapi32`/`user32` via
//! `libloading`, comme `trash.rs`), sans dépendance ajoutée.
//!
//! Sécurité et bornes :
//! - mutex `Local\…` (session utilisateur, jamais global) et
//!   canal nommé rejetant les clients distants, avec un
//!   descripteur de sécurité limité au seul utilisateur
//!   courant, construit depuis le SID réel
//!   du jeton, jamais « tout le monde » ;
//! - `FILE_FLAG_FIRST_PIPE_INSTANCE` : si un autre processus
//!   a pré-créé le canal, l'instance principale ne s'y
//!   branche pas et réessaie ; la seconde invocation vérifie
//!   en plus que le processus serveur est bien le même
//!   exécutable qu'elle avant d'envoyer le moindre chemin,
//!   et le serveur vérifie symétriquement le client ;
//! - le canal ne transporte que le protocole d'ouverture
//!   existant (`install::encode_open_request`), borné en
//!   taille, en nombre d'éléments et en longueur par élément,
//!   avec délais partout : aucune commande arbitraire n'est
//!   exécutable par ce canal, seuls des chemins/adresses
//!   validés comme au lancement normal sont ouverts, et
//!   l'instance principale les revalide à la réception ;
//! - l'accusé de réception n'est envoyé qu'après prise en
//!   charge par l'interface (minuterie du thread principal).
//!   Si l'interface ne prend pas la demande dans le délai
//!   (modale longue, gel), la demande est retirée de la file
//!   avant de répondre « réessaie » : la seconde invocation
//!   réessaie jusqu'à son échéance, puis ouvre sa propre
//!   fenêtre pour ne pas perdre les fichiers — sans doublon
//!   en file. Un accusé perdu après acceptation est couvert
//!   par une déduplication (PID client + empreinte du
//!   message) : la retransmission est ré-accusée sans
//!   rouvrir. Reste un cas étroit assumé : accusé perdu ET
//!   instance principale muette jusqu'à l'échéance de la
//!   seconde invocation, qui ouvre alors sa fenêtre ; si la
//!   principale se réveille ensuite, le même fichier peut
//!   s'ouvrir des deux côtés. Ne rien perdre prime alors sur
//!   le doublon rare, et la notice affichée le dit.
//! - mutex abandonné (instance précédente plantée pendant
//!   qu'un handle gardait l'objet vivant) ou libéré entre
//!   temps : la seconde invocation reprend proprement la
//!   place d'instance principale au lieu d'ouvrir un doublon.
//!
//! Nouvelle fenêtre explicite : les menus « nouvelle
//! fenêtre » relancent le processus avec l'argument interne
//! exact [`NEW_WINDOW_ARG`] en première position. Il n'est
//! jamais écrit dans les associations de fichiers (la
//! commande enregistrée reste `"exe" "%1"`), donc un
//! double-clic ne peut pas le produire ; le taper à la main
//! revient au geste explicite des menus, sans privilège
//! supplémentaire. Une fenêtre ainsi ouverte ne prend ni le
//! mutex ni le canal : les invocations normales suivantes
//! continuent d'aller à l'instance principale.
//!
//! Limites honnêtes : Windows uniquement (ailleurs, chaque
//! invocation est indépendante, comme avant) ; une copie de
//! l'exécutable à un autre chemin est refusée par la
//! vérification d'identité et ouvre sa propre fenêtre avec
//! notice ; instance principale élevée (administrateur) et
//! seconde invocation normale : l'isolation d'intégrité
//! Windows peut refuser le canal, même repli avec notice —
//! ne pas lancer Pandia en administrateur ; le retour au
//! premier plan reste soumis aux règles Windows
//! anti-vol-de-focus (`AllowSetForegroundWindow` aide, sans
//! garantie : au pire l'icône de la barre des tâches clignote).

use crate::install;
use crate::launch;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Argument interne exact de la nouvelle fenêtre explicite.
/// Reconnu uniquement en première position, retiré avant
/// toute validation ; jamais présent dans les associations.
pub const NEW_WINDOW_ARG: &str = "--pandia-neuf-fenetre-supplementaire";

/// Borne dure d'un message du canal (500 éléments max par
/// `launch::MAX_LAUNCH_ITEMS`, chemins longs compris).
pub const MAX_PIPE_MESSAGE_BYTES: usize = 1_048_576;
/// Longueur maximale d'un élément transmis (chemin Windows
/// étendu ou adresse) ; au-delà, refus, jamais troncature.
pub const MAX_FORWARDED_ITEM_CHARS: usize = 32_768;
/// Demandes en attente de l'interface, au plus.
pub const MAX_PENDING_REQUESTS: usize = 16;
/// Échéance totale d'une seconde invocation qui transmet.
pub const FORWARD_DEADLINE_MS: u64 = 14_000;
/// Attente de prise en charge par l'interface avant
/// retrait de la file et réponse « réessaie ».
pub const UI_ACK_WAIT_MS: u64 = 6_000;
/// Fenêtre de déduplication des accusés perdus.
pub const DEDUP_WINDOW_MS: u64 = 60_000;
const MAX_DEDUP_ENTRIES: usize = 64;

/// Sépare l'argument interne de nouvelle fenêtre : reconnu
/// seulement s'il est exactement le premier argument (celui
/// que `spawn_new_window` pose). Ailleurs, il sera écarté
/// comme option par la validation de lancement, sans effet.
pub fn extract_new_window_bypass(args: Vec<String>) -> (bool, Vec<String>) {
    match args.split_first() {
        Some((first, rest)) if first == NEW_WINDOW_ARG => (true, rest.to_vec()),
        _ => (false, args),
    }
}

/// Validation identique au lancement existant, partagée par
/// l'invocation directe, la seconde invocation avant envoi
/// et l'instance principale à la réception : adresses de
/// flux ou fichiers locaux existants seulement, puis
/// `launch::launch_items` (extensions média, doublons,
/// borne 500). Les chemins locaux relatifs sont rendus
/// absolus depuis `cwd` : transmis à une instance dont le
/// dossier courant peut différer, ils désigneraient sinon
/// un autre fichier. `exists` est injecté pour tester sans
/// disque ; l'existence est vérifiée avant la borne 500,
/// comme au lancement actuel. Une liste locale
/// (`.m3u`/`.m3u8`/`.pls`) existante est dépliée en ses
/// médias à sa place, titres et durées annoncés compris :
/// double-cliquer la playlist que Pandia vient
/// d'enregistrer doit la rouvrir avec ses titres, pas
/// être écarté comme non-média.
pub fn validated_launch_items(
    items: Vec<String>,
    cwd: Option<&Path>,
    exists: impl Fn(&str) -> bool,
) -> Vec<launch::LaunchItem> {
    validated_parts(items, cwd, exists).1
}

/// Même validation, en gardant aussi la liste d'origine
/// retenue (avant dépliage des listes) : c'est elle qu'une
/// seconde invocation transmet à l'instance ouverte, qui
/// la revalide et déplie elle-même — les titres et durées
/// `#EXTINF`/`TitleN` sont ainsi relus à la réception au
/// lieu d'être perdus dans un dépliage côté émetteur, et
/// le message reste petit (une liste, pas ses 500 médias).
fn validated_parts(
    items: Vec<String>,
    cwd: Option<&Path>,
    exists: impl Fn(&str) -> bool,
) -> (Vec<String>, Vec<launch::LaunchItem>) {
    let mut kept = Vec::new();
    for item in items {
        let clean = item.trim().trim_matches('"').trim().to_string();
        if launch::is_stream_url(&clean) {
            kept.push(clean);
            continue;
        }
        // Absolutiser AVANT le test d'existence : tester le
        // chemin relatif brut le résolvait depuis le dossier
        // courant du processus, pas depuis `cwd` — un
        // fichier relatif valide était écarté dès que les
        // deux différaient.
        let path = Path::new(&clean);
        let candidate = if path.is_absolute() {
            clean
        } else if let Some(cwd) = cwd {
            cwd.join(path).to_string_lossy().into_owned()
        } else {
            clean
        };
        if exists(&candidate) {
            kept.push(candidate);
        }
    }
    let (expanded, _ignored) = launch::expand_playlist_items(
        kept.iter().map(|item| launch::LaunchItem::new(item.clone()))
            .collect(),
        exists,
    );
    (kept, launch::launch_items(expanded))
}

/// Ce qu'une seconde invocation transmet : la liste
/// d'origine retenue quand elle tient dans la borne du
/// canal (l'instance ouverte revalide, déplie et relit
/// titres et durées), sinon les chemins déjà dépliés et
/// bornés à 500 — sélection géante où les titres sont
/// perdus, mais aucun fichier, plutôt qu'un repli en
/// fenêtre séparée.
#[cfg_attr(not(windows), allow(dead_code))]
fn forward_items(
    kept: Vec<String>,
    expanded: &[launch::LaunchItem],
) -> Vec<String> {
    if kept.len() <= launch::MAX_LAUNCH_ITEMS {
        kept
    } else {
        expanded.iter().map(|item| item.path.clone()).collect()
    }
}

/// Encode une demande bornée pour le canal. `None` si un
/// élément est trop long ou si le message dépasse la borne :
/// l'appelant ouvre alors sa propre fenêtre plutôt que de
/// tronquer la liste en silence.
pub fn encode_bounded(items: &[String]) -> Option<String> {
    if items.len() > launch::MAX_LAUNCH_ITEMS
        || items.iter().any(|i| i.chars().count() > MAX_FORWARDED_ITEM_CHARS)
    {
        return None;
    }
    let msg = install::encode_open_request(items)?;
    (msg.len() <= MAX_PIPE_MESSAGE_BYTES).then_some(msg)
}

/// Accusé du serveur, message séparé du protocole
/// d'ouverture existant (inchangé) : accepté après prise en
/// charge par l'interface, ou à réessayer (file pleine,
/// interface pas encore prête, demande retirée).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForwardAck {
    Accepted,
    Retry,
}

pub fn encode_ack(ack: ForwardAck) -> &'static str {
    match ack {
        ForwardAck::Accepted => "PANDIA-NEUF/1 OK",
        ForwardAck::Retry => "PANDIA-NEUF/1 RETRY",
    }
}

pub fn decode_ack(msg: &[u8]) -> Option<ForwardAck> {
    match std::str::from_utf8(msg).ok()?.trim_end_matches(['\r', '\n']) {
        "PANDIA-NEUF/1 OK" => Some(ForwardAck::Accepted),
        "PANDIA-NEUF/1 RETRY" => Some(ForwardAck::Retry),
        _ => None,
    }
}

/// Même exécutable ? Comparaison Windows : casse et
/// séparateurs ignorés, préfixe verbatim `\\?\` retiré des
/// deux côtés. Sert à refuser un canal squatté par un autre
/// programme de la même session avant tout envoi de chemin.
pub fn same_exe_path(a: &str, b: &str) -> bool {
    fn norm(p: &str) -> String {
        let p = p.trim().replace('/', "\\");
        let p = match p.strip_prefix(r"\\?\UNC\") {
            Some(rest) => format!(r"\\{rest}"),
            None => p.strip_prefix(r"\\?\").unwrap_or(&p).to_string(),
        };
        p.to_ascii_lowercase()
    }
    !a.trim().is_empty() && norm(a) == norm(b)
}

/// Empreinte FNV-1a du message, pour la déduplication des
/// retransmissions après accusé perdu (avec le PID client).
pub fn payload_fingerprint(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Que faire quand la transmission a échoué jusqu'à
/// l'échéance et que le mutex est toujours tenu : avec des
/// fichiers, ouvrir sa propre fenêtre pour ne rien perdre ;
/// sans fichier (simple retour au premier plan), quitter en
/// silence plutôt qu'ouvrir une fenêtre d'accueil en double.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForwardFailureFallback {
    OpenOwnWindow,
    ExitQuietly,
}

/// Faut-il lancer une nouvelle tentative ? La première,
/// toujours. Ensuite seulement s'il reste assez de temps
/// pour recevoir l'accusé OU le retrait côté serveur
/// (`UI_ACK_WAIT_MS` + marge) : sinon la demande resterait
/// en file pendant que cette invocation replie sur sa
/// propre fenêtre, et l'instance principale réveillée
/// ouvrirait le même fichier en double.
pub fn should_start_attempt(first: bool, remaining_ms: u64) -> bool {
    first || remaining_ms > UI_ACK_WAIT_MS + 2_500
}

/// Même garde juste avant l'écriture : une connexion obtenue
/// tard (canal occupé par un client lent) ne doit pas partir
/// s'il ne reste pas de quoi recevoir accusé ou retrait.
pub fn should_write_before_deadline(remaining_ms: u64) -> bool {
    remaining_ms > UI_ACK_WAIT_MS + 2_500
}

pub fn fallback_after_forward_failure(items_empty: bool) -> ForwardFailureFallback {
    if items_empty {
        ForwardFailureFallback::ExitQuietly
    } else {
        ForwardFailureFallback::OpenOwnWindow
    }
}

// ------------------------------------------------------------------
// File partagée serveur -> interface (pure, testable sans Windows)
// ------------------------------------------------------------------

struct PendingInner {
    id: u64,
    client_pid: u32,
    fingerprint: u64,
    items: Vec<String>,
    ack_tx: SyncSender<()>,
}

/// Demande prise en charge par l'interface : l'accusé part
/// quand elle appelle [`PendingRequest::acknowledge`], après
/// ouverture/focus. Sans appel, le serveur conclut à la
/// prise en charge dès le retrait de la file (voir
/// `retract`), jamais à une perte silencieuse.
pub struct PendingRequest {
    pub items: Vec<String>,
    ack_tx: SyncSender<()>,
    queue: std::sync::Weak<SharedQueue>,
    client_pid: u32,
    fingerprint: u64,
}

impl PendingRequest {
    pub fn acknowledge(self) {
        // Déduplication marquée seulement à l'accusé réel,
        // après ouverture/focus, jamais à la prise en file.
        if let Some(queue) = self.queue.upgrade() {
            queue.mark_accepted(self.client_pid, self.fingerprint, Instant::now());
        }
        let _ = self.ack_tx.send(());
    }
}

pub enum EnqueueOutcome {
    Queued { id: u64, ack_rx: Receiver<()> },
    /// Même client, même message, déjà accepté : ré-accuser
    /// sans rouvrir (accusé précédent perdu en route).
    DuplicateAccepted,
    /// File pleine : répondre « réessaie ».
    Full,
}

struct QueueInner {
    pending: VecDeque<PendingInner>,
    accepted: VecDeque<(u32, u64, Instant)>,
    next_id: u64,
}

/// File bornée entre le thread du canal et la minuterie de
/// l'interface, avec déduplication des demandes acceptées.
pub struct SharedQueue {
    inner: Mutex<QueueInner>,
}

impl SharedQueue {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(QueueInner {
                pending: VecDeque::new(),
                accepted: VecDeque::new(),
                next_id: 1,
            }),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, QueueInner> {
        // Un panic passé ne doit pas bloquer le canal.
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn enqueue(
        &self,
        client_pid: u32,
        fingerprint: u64,
        items: Vec<String>,
        now: Instant,
    ) -> EnqueueOutcome {
        let mut inner = self.lock();
        inner.accepted.retain(|(_, _, at)| {
            now.duration_since(*at) <= Duration::from_millis(DEDUP_WINDOW_MS)
        });
        if inner
            .accepted
            .iter()
            .any(|(pid, fp, _)| *pid == client_pid && *fp == fingerprint)
        {
            return EnqueueOutcome::DuplicateAccepted;
        }
        if inner.pending.len() >= MAX_PENDING_REQUESTS {
            return EnqueueOutcome::Full;
        }
        let (ack_tx, ack_rx) = sync_channel(1);
        let id = inner.next_id;
        inner.next_id = inner.next_id.wrapping_add(1).max(1);
        inner.pending.push_back(PendingInner {
            id,
            client_pid,
            fingerprint,
            items,
            ack_tx,
        });
        EnqueueOutcome::Queued { id, ack_rx }
    }

    /// Retire toutes les demandes en attente, dans l'ordre
    /// d'arrivée. Acceptées pour déduplication seulement
    /// à l'accusé. Appelé par la minuterie de l'interface.
    pub fn take_all(self: &Arc<Self>, _now: Instant) -> Vec<PendingRequest> {
        let taken: Vec<PendingInner> = {
            let mut inner = self.lock();
            inner.pending.drain(..).collect()
        };
        taken
            .into_iter()
            .map(|req| PendingRequest {
                items: req.items,
                ack_tx: req.ack_tx,
                queue: Arc::downgrade(self),
                client_pid: req.client_pid,
                fingerprint: req.fingerprint,
            })
            .collect()
    }

    fn mark_accepted(&self, client_pid: u32, fingerprint: u64, now: Instant) {
        let mut inner = self.lock();
        inner.accepted.push_back((client_pid, fingerprint, now));
        while inner.accepted.len() > MAX_DEDUP_ENTRIES {
            inner.accepted.pop_front();
        }
    }

    /// Retire une demande encore en file (délai d'interface
    /// écoulé) : `true` si elle y était, donc rien ne sera
    /// ouvert par l'instance principale et la seconde
    /// invocation peut réessayer ou ouvrir sa fenêtre sans
    /// doublon. `false` = déjà prise en charge, accuser.
    pub fn retract(&self, id: u64) -> bool {
        let mut inner = self.lock();
        match inner.pending.iter().position(|req| req.id == id) {
            Some(pos) => {
                inner.pending.remove(pos);
                true
            }
            None => false,
        }
    }

    pub fn pending_len(&self) -> usize {
        self.lock().pending.len()
    }
}

impl Default for SharedQueue {
    fn default() -> Self {
        Self::new()
    }
}

// ------------------------------------------------------------------
// Porte d'entrée au lancement
// ------------------------------------------------------------------

/// Garde de l'instance principale : tient le mutex Windows
/// (propriété du thread principal, qui vit jusqu'à la
/// fermeture — un mutex Windows appartient à un thread, pas
/// au processus ; la garde n'est donc ni `Send` ni `Sync`)
/// et la file des demandes transmises. À garder vivante dans
/// `main` jusqu'après `app.run()` et les sauvegardes.
pub struct PrimaryGuard {
    queue: Arc<SharedQueue>,
    #[cfg(windows)]
    mutex_handle: usize,
    _not_send: std::marker::PhantomData<*mut ()>,
}

impl PrimaryGuard {
    pub fn queue(&self) -> Arc<SharedQueue> {
        self.queue.clone()
    }
}

#[cfg(windows)]
impl Drop for PrimaryGuard {
    fn drop(&mut self) {
        windows::release_mutex(self.mutex_handle);
    }
}

/// Issue de la porte d'entrée, avant toute fenêtre, tout
/// réglage et tout historique : une seconde invocation qui a
/// transmis ne doit toucher à aucun fichier partagé.
pub struct GateOutcome {
    /// `true` : transmis (ou simple focus demandé) à
    /// l'instance ouverte, quitter sans fenêtre.
    pub forwarded: bool,
    /// Éléments validés à ouvrir dans cette fenêtre
    /// (premier en lecture, reste en file, comme avant).
    pub items: Vec<launch::LaunchItem>,
    /// Présente si cette invocation est l'instance
    /// principale ; absente pour une fenêtre supplémentaire
    /// explicite, un repli, ou hors Windows.
    pub guard: Option<PrimaryGuard>,
    /// Notice honnête à afficher (repli fenêtre séparée…).
    pub notice: Option<String>,
}

impl GateOutcome {
    fn run(items: Vec<launch::LaunchItem>, guard: Option<PrimaryGuard>, notice: Option<String>) -> Self {
        Self { forwarded: false, items, guard, notice }
    }
    #[cfg_attr(not(windows), allow(dead_code))]
    fn forwarded() -> Self {
        Self { forwarded: true, items: Vec::new(), guard: None, notice: None }
    }
}

/// À appeler en tout premier dans `main`, avec les arguments
/// bruts (sans le nom du programme). Valide comme le
/// lancement existant, puis, sous Windows et hors nouvelle
/// fenêtre explicite, devient l'instance principale ou
/// transmet à celle qui tourne déjà.
pub fn gate(raw_args: Vec<String>) -> GateOutcome {
    let (new_window, args) = extract_new_window_bypass(raw_args);
    let cwd = std::env::current_dir().ok();
    let (kept, items) = validated_parts(args, cwd.as_deref(), |item| {
        Path::new(item).is_file()
    });
    if new_window {
        // Fenêtre supplémentaire explicite : ni mutex ni
        // canal, l'instance principale garde la main.
        return GateOutcome::run(items, None, None);
    }
    #[cfg(windows)]
    {
        let forward = forward_items(kept, &items);
        windows::gate(items, forward)
    }
    #[cfg(not(windows))]
    {
        let _ = kept;
        GateOutcome::run(items, None, None)
    }
}

// ------------------------------------------------------------------
// Windows : FFI chargé dynamiquement, aucune dépendance ajoutée
// ------------------------------------------------------------------

#[cfg(windows)]
mod windows {
    use super::*;
    use std::ffi::c_void;

    type Handle = *mut c_void;
    const INVALID_HANDLE: usize = usize::MAX; // INVALID_HANDLE_VALUE (-1)

    const ERROR_FILE_NOT_FOUND: u32 = 2;
    const ERROR_ACCESS_DENIED: u32 = 5;
    const ERROR_ALREADY_EXISTS: u32 = 183;
    const ERROR_MORE_DATA: u32 = 234;
    const ERROR_PIPE_BUSY: u32 = 231;
    const ERROR_PIPE_CONNECTED: u32 = 535;
    const ERROR_IO_PENDING: u32 = 997;

    const WAIT_OBJECT_0: u32 = 0;
    const WAIT_ABANDONED: u32 = 0x80;
    const WAIT_TIMEOUT: u32 = 258;
    const INFINITE: u32 = u32::MAX;

    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
    const FILE_FLAG_FIRST_PIPE_INSTANCE: u32 = 0x0008_0000;
    const PIPE_ACCESS_DUPLEX: u32 = 0x0000_0003;
    const PIPE_TYPE_MESSAGE: u32 = 0x0000_0004;
    const PIPE_READMODE_MESSAGE: u32 = 0x0000_0002;
    const PIPE_REJECT_REMOTE_CLIENTS: u32 = 0x0000_0008;
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER_CLASS: u32 = 1;
    const SDDL_REVISION_1: u32 = 1;

    type FnCreateMutexW =
        unsafe extern "system" fn(*const SecurityAttributes, i32, *const u16) -> Handle;
    type FnWaitForSingleObject = unsafe extern "system" fn(Handle, u32) -> u32;
    type FnReleaseMutex = unsafe extern "system" fn(Handle) -> i32;
    type FnCloseHandle = unsafe extern "system" fn(Handle) -> i32;
    type FnGetLastError = unsafe extern "system" fn() -> u32;
    type FnCreateNamedPipeW = unsafe extern "system" fn(
        *const u16, u32, u32, u32, u32, u32, u32, *const SecurityAttributes,
    ) -> Handle;
    type FnConnectNamedPipe = unsafe extern "system" fn(Handle, *mut Overlapped) -> i32;
    type FnDisconnectNamedPipe = unsafe extern "system" fn(Handle) -> i32;
    type FnCreateFileW = unsafe extern "system" fn(
        *const u16, u32, u32, *mut c_void, u32, u32, Handle,
    ) -> Handle;
    type FnReadFile =
        unsafe extern "system" fn(Handle, *mut u8, u32, *mut u32, *mut Overlapped) -> i32;
    type FnWriteFile =
        unsafe extern "system" fn(Handle, *const u8, u32, *mut u32, *mut Overlapped) -> i32;
    type FnWaitNamedPipeW = unsafe extern "system" fn(*const u16, u32) -> i32;
    type FnGetNamedPipeProcessId = unsafe extern "system" fn(Handle, *mut u32) -> i32;
    type FnSetNamedPipeHandleState =
        unsafe extern "system" fn(Handle, *const u32, *const u32, *const u32) -> i32;
    type FnCreateEventW =
        unsafe extern "system" fn(*mut c_void, i32, i32, *const u16) -> Handle;
    type FnCancelIoEx = unsafe extern "system" fn(Handle, *mut Overlapped) -> i32;
    type FnGetOverlappedResult =
        unsafe extern "system" fn(Handle, *mut Overlapped, *mut u32, i32) -> i32;
    type FnOpenProcess = unsafe extern "system" fn(u32, i32, u32) -> Handle;
    type FnQueryFullProcessImageNameW =
        unsafe extern "system" fn(Handle, u32, *mut u16, *mut u32) -> i32;
    type FnGetCurrentProcess = unsafe extern "system" fn() -> Handle;
    type FnLocalFree = unsafe extern "system" fn(Handle) -> Handle;

    /// Pointeurs de fonctions `kernel32`, copiables. La
    /// bibliothèque doit rester chargée tant qu'on les
    /// appelle : chaque portée (porte, thread serveur,
    /// libération du mutex) garde sa `Library` vivante.
    #[derive(Clone, Copy)]
    struct Kernel {
        create_mutex: FnCreateMutexW,
        wait_for_single_object: FnWaitForSingleObject,
        release_mutex: FnReleaseMutex,
        close_handle: FnCloseHandle,
        get_last_error: FnGetLastError,
        create_named_pipe: FnCreateNamedPipeW,
        connect_named_pipe: FnConnectNamedPipe,
        disconnect_named_pipe: FnDisconnectNamedPipe,
        create_file: FnCreateFileW,
        read_file: FnReadFile,
        write_file: FnWriteFile,
        wait_named_pipe: FnWaitNamedPipeW,
        get_named_pipe_server_pid: FnGetNamedPipeProcessId,
        get_named_pipe_client_pid: FnGetNamedPipeProcessId,
        set_named_pipe_handle_state: FnSetNamedPipeHandleState,
        create_event: FnCreateEventW,
        cancel_io_ex: FnCancelIoEx,
        get_overlapped_result: FnGetOverlappedResult,
        open_process: FnOpenProcess,
        query_full_process_image_name: FnQueryFullProcessImageNameW,
        get_current_process: FnGetCurrentProcess,
        local_free: FnLocalFree,
    }

    type FnOpenProcessToken =
        unsafe extern "system" fn(Handle, u32, *mut Handle) -> i32;
    type FnGetTokenInformation =
        unsafe extern "system" fn(Handle, u32, *mut c_void, u32, *mut u32) -> i32;
    type FnConvertSidToStringSidW =
        unsafe extern "system" fn(Handle, *mut *mut u16) -> i32;
    type FnConvertStringSdW = unsafe extern "system" fn(
        *const u16, u32, *mut Handle, *mut u32,
    ) -> i32;

    #[derive(Clone, Copy)]
    struct Advapi {
        open_process_token: FnOpenProcessToken,
        get_token_information: FnGetTokenInformation,
        convert_sid_to_string_sid: FnConvertSidToStringSidW,
        convert_string_sd: FnConvertStringSdW,
    }

    #[repr(C)]
    struct SecurityAttributes {
        length: u32,
        security_descriptor: Handle,
        inherit_handle: i32,
    }
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(std::mem::size_of::<SecurityAttributes>() == 24);

    /// `OVERLAPPED` de winbase.h (union Offset/Pointer :
    /// deux `u32` suffisent, on ne s'en sert pas).
    #[repr(C)]
    struct Overlapped {
        internal: usize,
        internal_high: usize,
        offset: u32,
        offset_high: u32,
        event: Handle,
    }
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(std::mem::size_of::<Overlapped>() == 32);

    /// `TOKEN_USER` : SID + attributs.
    #[repr(C)]
    struct TokenUser {
        sid: Handle,
        attributes: u32,
    }


    /// Charge une DLL système par nom fixe uniquement
    /// (kernel32/advapi32/user32, jamais un chemin venu
    /// d'ailleurs) : même patron que `trash.rs`.
    fn load_library(name: &str) -> Result<libloading::Library, libloading::Error> {
        // Safety : noms fixes de DLL système ci-dessus,
        // aucun code tiers chargé par ce chemin.
        unsafe { libloading::Library::new(name) }
    }

    fn load_kernel(lib: &libloading::Library) -> Option<Kernel> {
        unsafe {
            macro_rules! sym {
                ($name:literal, $ty:ty) => {
                    *lib.get::<$ty>($name).ok()?
                };
            }
            Some(Kernel {
                create_mutex: sym!(b"CreateMutexW\0", FnCreateMutexW),
                wait_for_single_object: sym!(b"WaitForSingleObject\0", FnWaitForSingleObject),
                release_mutex: sym!(b"ReleaseMutex\0", FnReleaseMutex),
                close_handle: sym!(b"CloseHandle\0", FnCloseHandle),
                get_last_error: sym!(b"GetLastError\0", FnGetLastError),
                create_named_pipe: sym!(b"CreateNamedPipeW\0", FnCreateNamedPipeW),
                connect_named_pipe: sym!(b"ConnectNamedPipe\0", FnConnectNamedPipe),
                disconnect_named_pipe: sym!(b"DisconnectNamedPipe\0", FnDisconnectNamedPipe),
                create_file: sym!(b"CreateFileW\0", FnCreateFileW),
                read_file: sym!(b"ReadFile\0", FnReadFile),
                write_file: sym!(b"WriteFile\0", FnWriteFile),
                wait_named_pipe: sym!(b"WaitNamedPipeW\0", FnWaitNamedPipeW),
                get_named_pipe_server_pid: sym!(
                    b"GetNamedPipeServerProcessId\0", FnGetNamedPipeProcessId),
                get_named_pipe_client_pid: sym!(
                    b"GetNamedPipeClientProcessId\0", FnGetNamedPipeProcessId),
                set_named_pipe_handle_state: sym!(
                    b"SetNamedPipeHandleState\0", FnSetNamedPipeHandleState),
                create_event: sym!(b"CreateEventW\0", FnCreateEventW),
                cancel_io_ex: sym!(b"CancelIoEx\0", FnCancelIoEx),
                get_overlapped_result: sym!(
                    b"GetOverlappedResult\0", FnGetOverlappedResult),
                open_process: sym!(b"OpenProcess\0", FnOpenProcess),
                query_full_process_image_name: sym!(
                    b"QueryFullProcessImageNameW\0", FnQueryFullProcessImageNameW),
                get_current_process: sym!(b"GetCurrentProcess\0", FnGetCurrentProcess),
                local_free: sym!(b"LocalFree\0", FnLocalFree),
            })
        }
    }

    fn load_advapi(lib: &libloading::Library) -> Option<Advapi> {
        unsafe {
            macro_rules! sym {
                ($name:literal, $ty:ty) => {
                    *lib.get::<$ty>($name).ok()?
                };
            }
            Some(Advapi {
                open_process_token: sym!(b"OpenProcessToken\0", FnOpenProcessToken),
                get_token_information: sym!(
                    b"GetTokenInformation\0", FnGetTokenInformation),
                convert_sid_to_string_sid: sym!(
                    b"ConvertSidToStringSidW\0", FnConvertSidToStringSidW),
                convert_string_sd: sym!(
                    b"ConvertStringSecurityDescriptorToSecurityDescriptorW\0",
                    FnConvertStringSdW),
            })
        }
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// Lit une chaîne large terminée par zéro, bornée.
    /// # Safety : `ptr` doit désigner une chaîne large
    /// terminée par zéro d'au plus `max` unités, allouée par
    /// l'API appelée (SID converti), vivante pendant l'appel.
    unsafe fn wide_to_string(ptr: *const u16, max: usize) -> Option<String> {
        if ptr.is_null() {
            return None;
        }
        let mut len = 0;
        while len < max && *ptr.add(len) != 0 {
            len += 1;
        }
        if len == max {
            return None;
        }
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len)))
    }

    /// Handle possédé, fermé à la destruction.
    struct OwnedHandle {
        handle: usize,
        close: FnCloseHandle,
    }

    impl OwnedHandle {
        fn new(handle: Handle, close: FnCloseHandle) -> Option<Self> {
            let raw = handle as usize;
            if raw == 0 || raw == INVALID_HANDLE {
                None
            } else {
                Some(Self { handle: raw, close })
            }
        }
        fn get(&self) -> Handle {
            self.handle as Handle
        }
        fn into_raw(self) -> usize {
            let raw = self.handle;
            std::mem::forget(self);
            raw
        }
    }

    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            unsafe { (self.close)(self.handle as Handle) };
        }
    }

    /// Descripteur de sécurité limité au seul utilisateur
    /// courant (SID réel du jeton ; ni SYSTEM ni
    /// administrateurs : un autre compte, même élevé, n'a
    /// pas à ouvrir des fichiers dans ce lecteur),
    /// DACL protégée (pas d'héritage). À libérer par
    /// `LocalFree` après création de l'objet : Windows copie
    /// le descripteur dans l'objet créé. `None` = échec, le
    /// canal n'est alors pas créé (jamais de repli ouvert à
    /// tout le monde pour le canal).
    fn build_security_descriptor(kernel: &Kernel, advapi: &Advapi) -> Option<Handle> {
        unsafe {
            let mut token: Handle = std::ptr::null_mut();
            if (advapi.open_process_token)(
                (kernel.get_current_process)(), TOKEN_QUERY, &mut token,
            ) == 0
            {
                return None;
            }
            let token = OwnedHandle::new(token, kernel.close_handle)?;
            let mut needed: u32 = 0;
            (advapi.get_token_information)(
                token.get(), TOKEN_USER_CLASS, std::ptr::null_mut(), 0, &mut needed,
            );
            if needed == 0 || needed > 4096 {
                return None;
            }
            let mut buffer = vec![0u8; needed as usize];
            if (advapi.get_token_information)(
                token.get(),
                TOKEN_USER_CLASS,
                buffer.as_mut_ptr() as *mut c_void,
                needed,
                &mut needed,
            ) == 0
            {
                return None;
            }
            if (needed as usize) < std::mem::size_of::<TokenUser>() {
                return None;
            }
            // Lecture non alignée : le tampon est en octets.
            let user = std::ptr::read_unaligned(buffer.as_ptr() as *const TokenUser);
            // Le SID doit désigner l'intérieur du tampon
            // rempli par l'API, jamais une adresse libre.
            let sid_addr = user.sid as usize;
            let buf_start = buffer.as_ptr() as usize;
            if user.sid.is_null()
                || sid_addr < buf_start
                || sid_addr >= buf_start + buffer.len()
            {
                return None;
            }
            let mut sid_text: *mut u16 = std::ptr::null_mut();
            if (advapi.convert_sid_to_string_sid)(user.sid, &mut sid_text) == 0 {
                return None;
            }
            let sid = wide_to_string(sid_text, 256);
            (kernel.local_free)(sid_text as Handle);
            let sid = sid?;
            // SID système, jamais de texte venu d'ailleurs :
            // lettres, chiffres et tirets seulement.
            if sid.is_empty()
                || !sid.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return None;
            }
            let sddl = wide(&format!(
                "D:P(A;;GA;;;{sid})"
            ));
            let mut sd: Handle = std::ptr::null_mut();
            if (advapi.convert_string_sd)(
                sddl.as_ptr(), SDDL_REVISION_1, &mut sd, std::ptr::null_mut(),
            ) == 0
                || sd.is_null()
            {
                return None;
            }
            Some(sd)
        }
    }

    /// Chemin de l'exécutable d'un processus, ou `None`.
    fn process_image_path(kernel: &Kernel, pid: u32) -> Option<String> {
        if pid == 0 {
            return None;
        }
        unsafe {
            let process = OwnedHandle::new(
                (kernel.open_process)(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid),
                kernel.close_handle,
            )?;
            let mut buffer = vec![0u16; 32_768];
            let mut size = buffer.len() as u32;
            if (kernel.query_full_process_image_name)(
                process.get(), 0, buffer.as_mut_ptr(), &mut size,
            ) == 0
                || size == 0
                || size as usize > buffer.len()
            {
                return None;
            }
            Some(String::from_utf16_lossy(&buffer[..size as usize]))
        }
    }

    /// Le processus `pid` est-il le même exécutable que nous ?
    fn is_same_exe(kernel: &Kernel, pid: u32) -> bool {
        let Ok(own) = std::env::current_exe() else {
            return false;
        };
        process_image_path(kernel, pid)
            .is_some_and(|other| same_exe_path(&own.to_string_lossy(), &other))
    }

    /// Autorise l'instance principale à revenir au premier
    /// plan (règle Windows anti-vol-de-focus : le processus
    /// au premier plan, ou celui qui vient de recevoir une
    /// entrée, peut passer le droit). Sans garantie.
    fn allow_foreground(pid: u32) {
        type FnAllowSetForegroundWindow = unsafe extern "system" fn(u32) -> i32;
        if let Ok(user32) = load_library("user32.dll") {
            if let Ok(allow) =
                unsafe { user32.get::<FnAllowSetForegroundWindow>(
                    b"AllowSetForegroundWindow\0") }
            {
                unsafe { allow(pid) };
            }
        }
    }

    enum IoOutcome {
        Done(usize),
        /// Message plus grand que le tampon : `usize` octets
        /// lus, la suite du même message reste à lire.
        MoreData(usize),
        Failed(u32),
    }

    /// Exécute une opération overlapped bornée en temps.
    /// `start` lance l'opération (ReadFile/WriteFile/
    /// ConnectNamedPipe) avec la structure et un compteur
    /// d'octets transférés, et rend (succès immédiat,
    /// erreur). Achèvement immédiat : le compteur fait foi
    /// (dont `ERROR_MORE_DATA`/`ERROR_PIPE_CONNECTED`),
    /// sans `GetOverlappedResult` sur une E/S jamais mise
    /// en attente. En cas de délai écoulé, l'opération est
    /// annulée puis son achèvement attendu sans limite :
    /// la structure, l'événement, le tampon de l'appelant
    /// et la poignée ne sont libérés qu'une fois l'E/S
    /// terminée — jamais de libération sous une E/S en
    /// cours. L'annulation d'un canal nommé est traitée
    /// par le noyau et se termine ; attendre vaut mieux
    /// qu'un accès mémoire invalide.
    fn run_overlapped(
        kernel: &Kernel,
        handle: Handle,
        timeout_ms: u32,
        start: impl FnOnce(*mut Overlapped, *mut u32) -> (bool, u32),
    ) -> IoOutcome {
        unsafe {
            let event = match OwnedHandle::new(
                (kernel.create_event)(std::ptr::null_mut(), 1, 0, std::ptr::null()),
                kernel.close_handle,
            ) {
                Some(event) => event,
                None => return IoOutcome::Failed((kernel.get_last_error)()),
            };
            let mut ov = Box::new(Overlapped {
                internal: 0,
                internal_high: 0,
                offset: 0,
                offset_high: 0,
                event: event.get(),
            });
            let ov_ptr: *mut Overlapped = &mut *ov;
            let mut transferred: u32 = 0;
            let (ok, err) = start(ov_ptr, &mut transferred);
            if ok {
                return IoOutcome::Done(transferred as usize);
            }
            if err != ERROR_IO_PENDING {
                return if err == ERROR_MORE_DATA {
                    IoOutcome::MoreData(transferred as usize)
                } else {
                    IoOutcome::Failed(err)
                };
            }
            match (kernel.wait_for_single_object)(event.get(), timeout_ms) {
                WAIT_OBJECT_0 => overlapped_result(kernel, handle, ov_ptr),
                WAIT_TIMEOUT => {
                    (kernel.cancel_io_ex)(handle, ov_ptr);
                    // Achèvement attendu sans limite, voir doc.
                    (kernel.wait_for_single_object)(event.get(), INFINITE);
                    IoOutcome::Failed(WAIT_TIMEOUT)
                }
                _ => {
                    // Attente elle-même en échec : même règle,
                    // annuler et attendre la fin de l'E/S.
                    let err = (kernel.get_last_error)();
                    (kernel.cancel_io_ex)(handle, ov_ptr);
                    (kernel.wait_for_single_object)(event.get(), INFINITE);
                    IoOutcome::Failed(err)
                }
            }
        }
    }

    fn overlapped_result(
        kernel: &Kernel,
        handle: Handle,
        ov: *mut Overlapped,
    ) -> IoOutcome {
        unsafe {
            let mut transferred: u32 = 0;
            if (kernel.get_overlapped_result)(handle, ov, &mut transferred, 0) != 0 {
                IoOutcome::Done(transferred as usize)
            } else {
                let err = (kernel.get_last_error)();
                if err == ERROR_MORE_DATA {
                    IoOutcome::MoreData(transferred as usize)
                } else {
                    IoOutcome::Failed(err)
                }
            }
        }
    }

    /// Lit un message entier du canal (mode message),
    /// borné en taille et en temps total.
    fn read_message(
        kernel: &Kernel,
        handle: Handle,
        timeout_ms: u64,
        max_bytes: usize,
    ) -> Option<Vec<u8>> {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        let mut out: Vec<u8> = Vec::new();
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .map(|d| d.as_millis().min(u128::from(u32::MAX)) as u32)
                .unwrap_or(0);
            if remaining == 0 {
                return None;
            }
            let mut chunk = vec![0u8; 16_384];
            let chunk_ptr = chunk.as_mut_ptr();
            let chunk_len = chunk.len() as u32;
            let outcome = run_overlapped(kernel, handle, remaining, |ov, done| unsafe {
                let ok = (kernel.read_file)(
                    handle, chunk_ptr, chunk_len, done, ov,
                ) != 0;
                (ok, if ok { 0 } else { (kernel.get_last_error)() })
            });
            match outcome {
                IoOutcome::Done(n) => {
                    if n > chunk.len() || out.len() + n > max_bytes {
                        return None;
                    }
                    out.extend_from_slice(&chunk[..n]);
                    return Some(out);
                }
                IoOutcome::MoreData(n) => {
                    if n > chunk.len() || out.len() + n > max_bytes {
                        return None;
                    }
                    out.extend_from_slice(&chunk[..n]);
                }
                IoOutcome::Failed(_) => return None,
            }
        }
    }

    /// Écrit un message entier, borné en temps.
    fn write_message(
        kernel: &Kernel,
        handle: Handle,
        bytes: &[u8],
        timeout_ms: u32,
    ) -> bool {
        let ptr = bytes.as_ptr();
        let len = bytes.len() as u32;
        match run_overlapped(kernel, handle, timeout_ms, |ov, done| unsafe {
            let ok = (kernel.write_file)(
                handle, ptr, len, done, ov,
            ) != 0;
            (ok, if ok { 0 } else { (kernel.get_last_error)() })
        }) {
            IoOutcome::Done(n) => n == bytes.len(),
            _ => false,
        }
    }

    enum ForwardAttempt {
        Accepted,
        /// Réessayer jusqu'à l'échéance ; raison journalisée
        /// une fois par la porte.
        Retry(&'static str),
    }

    /// Une tentative de transmission : connexion, identité
    /// du serveur vérifiée avant tout envoi, écriture,
    /// accusé. Aucun chemin ne part vers un processus qui
    /// n'est pas le même exécutable.
    fn forward_once(
        kernel: &Kernel,
        message: &str,
        deadline: Instant,
    ) -> ForwardAttempt {
        let remaining_ms = |deadline: Instant| {
            deadline
                .checked_duration_since(Instant::now())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0)
        };
        let pipe_name = wide(install::SINGLE_INSTANCE_PIPE);
        // Canal à une instance : pendant qu'un autre client
        // est servi (accusé interface en attente), attendre
        // sa libération puis reconnecter aussitôt, plutôt
        // que repasser par le cycle de réessai de la porte.
        // Borné par l'échéance totale.
        let pipe = loop {
            let handle = unsafe {
                (kernel.create_file)(
                    pipe_name.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    std::ptr::null_mut(),
                    OPEN_EXISTING,
                    FILE_FLAG_OVERLAPPED,
                    std::ptr::null_mut(),
                )
            };
            if let Some(pipe) = OwnedHandle::new(handle, kernel.close_handle) {
                break pipe;
            }
            let err = unsafe { (kernel.get_last_error)() };
            if err != ERROR_PIPE_BUSY || remaining_ms(deadline) == 0 {
                return ForwardAttempt::Retry(match err {
                    ERROR_PIPE_BUSY => "canal occupé",
                    ERROR_FILE_NOT_FOUND => {
                        "canal pas encore créé (démarrage ?)"
                    }
                    ERROR_ACCESS_DENIED => {
                        "canal refusé (autre copie, élévation ou squat)"
                    }
                    _ => "connexion au canal impossible",
                });
            }
            let wait = remaining_ms(deadline).min(500) as u32;
            unsafe { (kernel.wait_named_pipe)(pipe_name.as_ptr(), wait) };
        };
        let mut server_pid: u32 = 0;
        let pid_ok = unsafe {
            (kernel.get_named_pipe_server_pid)(pipe.get(), &mut server_pid) != 0
        };
        if !pid_ok || !is_same_exe(kernel, server_pid) {
            return ForwardAttempt::Retry(
                "serveur du canal différent de cet exécutable, rien envoyé",
            );
        }
        // Droit de premier plan cédé AVANT l'envoi : c'est
        // pendant la prise en charge (minuterie interface)
        // que l'instance principale appelle le focus, pas
        // après l'accusé. Sans garantie, règle Windows.
        allow_foreground(server_pid);
        let read_mode = PIPE_READMODE_MESSAGE;
        unsafe {
            (kernel.set_named_pipe_handle_state)(
                pipe.get(), &read_mode, std::ptr::null(), std::ptr::null(),
            )
        };
        if !should_write_before_deadline(remaining_ms(deadline)) {
            return ForwardAttempt::Retry(
                "connexion trop tardive, rien envoyé pour éviter un doublon",
            );
        }
        if !write_message(
            kernel,
            pipe.get(),
            message.as_bytes(),
            remaining_ms(deadline).min(2_000) as u32,
        ) {
            return ForwardAttempt::Retry("écriture au canal impossible");
        }
        // L'accusé attend la prise en charge par l'interface
        // (UI_ACK_WAIT_MS côté serveur) : marge comprise,
        // sans dépasser l'échéance totale.
        let ack_timeout = remaining_ms(deadline).min(UI_ACK_WAIT_MS + 1_500);
        let Some(ack) = read_message(kernel, pipe.get(), ack_timeout, 64) else {
            return ForwardAttempt::Retry("accusé absent ou illisible");
        };
        match decode_ack(&ack) {
            Some(ForwardAck::Accepted) => ForwardAttempt::Accepted,
            Some(ForwardAck::Retry) => {
                ForwardAttempt::Retry("instance principale pas encore prête")
            }
            None => ForwardAttempt::Retry("accusé inconnu"),
        }
    }

    /// Thread serveur du canal de l'instance principale :
    /// crée le canal sécurisé (réessaie si squatté ou en
    /// échec), sert un client à la fois, boucle. Le thread
    /// vit autant que le processus ; la fermeture de
    /// l'application termine le processus, pas de poignée
    /// orpheline au-delà.
    fn server_loop(queue: Arc<SharedQueue>) {
        let Ok(kernel_lib) = load_library("kernel32.dll") else {
            eprintln!("[pandia-neuf] instance unique : kernel32 introuvable, canal fermé");
            return;
        };
        let Some(kernel) = load_kernel(&kernel_lib) else {
            eprintln!("[pandia-neuf] instance unique : fonctions kernel32 absentes, canal fermé");
            return;
        };
        let advapi_lib = load_library("advapi32.dll").ok();
        let advapi = advapi_lib.as_ref().and_then(load_advapi);
        let pipe_name = wide(install::SINGLE_INSTANCE_PIPE);
        let mut create_failed_logged = false;
        loop {
            // Sans descripteur de sécurité limité à
            // l'utilisateur, pas de canal : réessayer plutôt
            // qu'ouvrir un canal à tout le monde.
            let sd = advapi.and_then(|a| build_security_descriptor(&kernel, &a));
            let Some(sd) = sd else {
                if !create_failed_logged {
                    eprintln!("[pandia-neuf] instance unique : sécurité du canal indisponible, nouvel essai");
                    create_failed_logged = true;
                }
                std::thread::sleep(Duration::from_millis(500));
                continue;
            };
            let sa = SecurityAttributes {
                length: std::mem::size_of::<SecurityAttributes>() as u32,
                security_descriptor: sd,
                inherit_handle: 0,
            };
            let handle = unsafe {
                (kernel.create_named_pipe)(
                    pipe_name.as_ptr(),
                    PIPE_ACCESS_DUPLEX
                        | FILE_FLAG_OVERLAPPED
                        | FILE_FLAG_FIRST_PIPE_INSTANCE,
                    PIPE_TYPE_MESSAGE
                        | PIPE_READMODE_MESSAGE
                        | PIPE_REJECT_REMOTE_CLIENTS,
                    1,
                    65_536,
                    65_536,
                    0,
                    &sa,
                )
            };
            unsafe { (kernel.local_free)(sd) };
            let Some(pipe) = OwnedHandle::new(handle, kernel.close_handle) else {
                if !create_failed_logged {
                    let err = unsafe { (kernel.get_last_error)() };
                    eprintln!(
                        "[pandia-neuf] instance unique : création du canal refusée (code {err}), nouvel essai"
                    );
                    create_failed_logged = true;
                }
                std::thread::sleep(Duration::from_millis(250));
                continue;
            };
            create_failed_logged = false;
            let connected = match run_overlapped(&kernel, pipe.get(), INFINITE, |ov, _done| unsafe {
                let ok = (kernel.connect_named_pipe)(pipe.get(), ov) != 0;
                (ok, if ok { 0 } else { (kernel.get_last_error)() })
            }) {
                IoOutcome::Done(_) => true,
                // Client déjà connecté avant l'appel.
                IoOutcome::Failed(ERROR_PIPE_CONNECTED) => true,
                _ => false,
            };
            if connected {
                serve_client(&kernel, pipe.get(), &queue);
                unsafe { (kernel.disconnect_named_pipe)(pipe.get()) };
            }
        }
    }

    /// Sert un client connecté : identité vérifiée, message
    /// borné, protocole existant, file vers l'interface,
    /// accusé après prise en charge (ou retrait + réessaie).
    fn serve_client(kernel: &Kernel, pipe: Handle, queue: &SharedQueue) {
        let mut client_pid: u32 = 0;
        let pid_ok = unsafe {
            (kernel.get_named_pipe_client_pid)(pipe, &mut client_pid) != 0
        };
        if !pid_ok || !is_same_exe(kernel, client_pid) {
            eprintln!("[pandia-neuf] instance unique : client refusé (exécutable différent)");
            return;
        }
        let Some(bytes) = read_message(kernel, pipe, 5_000, MAX_PIPE_MESSAGE_BYTES)
        else {
            return;
        };
        let Ok(text) = std::str::from_utf8(&bytes) else {
            return;
        };
        let Some(items) = install::decode_open_request(text) else {
            eprintln!("[pandia-neuf] instance unique : message hors protocole refusé");
            return;
        };
        if items.len() > launch::MAX_LAUNCH_ITEMS
            || items.iter().any(|i| i.chars().count() > MAX_FORWARDED_ITEM_CHARS)
        {
            eprintln!("[pandia-neuf] instance unique : demande trop grande refusée");
            return;
        }
        let ack = match queue.enqueue(
            client_pid,
            payload_fingerprint(&bytes),
            items,
            Instant::now(),
        ) {
            EnqueueOutcome::DuplicateAccepted => ForwardAck::Accepted,
            EnqueueOutcome::Full => ForwardAck::Retry,
            EnqueueOutcome::Queued { id, ack_rx } => {
                match ack_rx.recv_timeout(Duration::from_millis(UI_ACK_WAIT_MS)) {
                    Ok(()) => ForwardAck::Accepted,
                    // Interface fermée/plantée après prise en
                    // file sans accusé : jamais Accepted, le
                    // client réessaie puis replie sans perte.
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        ForwardAck::Retry
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        // Interface pas prête : retirer avant
                        // de répondre, pour que le repli de la
                        // seconde invocation ne double pas
                        // l'ouverture. Déjà prise = acceptée.
                        if queue.retract(id) {
                            ForwardAck::Retry
                        } else {
                            ForwardAck::Accepted
                        }
                    }
                }
            }
        };
        write_message(kernel, pipe, encode_ack(ack).as_bytes(), 2_000);
    }

    /// Devient l'instance principale : garde du mutex +
    /// thread serveur du canal.
    fn become_primary(
        items: Vec<launch::LaunchItem>,
        mutex: OwnedHandle,
        notice: Option<String>,
    ) -> GateOutcome {
        let queue = Arc::new(SharedQueue::new());
        let server_queue = queue.clone();
        if let Err(e) = std::thread::Builder::new()
            .name("pandia-instance-unique".into())
            .spawn(move || server_loop(server_queue))
        {
            eprintln!("[pandia-neuf] instance unique : thread du canal impossible ({e})");
        }
        GateOutcome::run(
            items,
            Some(PrimaryGuard {
                queue,
                mutex_handle: mutex.into_raw(),
                _not_send: std::marker::PhantomData,
            }),
            notice,
        )
    }

    /// Porte Windows : mutex d'abord (qui est principal ?),
    /// transmission ensuite si un principal vivant tient le
    /// mutex, repli sans perte sinon.
    pub fn gate(
        items: Vec<launch::LaunchItem>,
        forward: Vec<String>,
    ) -> GateOutcome {
        let Ok(kernel_lib) = load_library("kernel32.dll") else {
            eprintln!("[pandia-neuf] instance unique : kernel32 introuvable, fenêtre indépendante");
            return GateOutcome::run(items, None, None);
        };
        let Some(kernel) = load_kernel(&kernel_lib) else {
            eprintln!("[pandia-neuf] instance unique : fonctions kernel32 absentes, fenêtre indépendante");
            return GateOutcome::run(items, None, None);
        };
        let advapi_lib = load_library("advapi32.dll").ok();
        let advapi = advapi_lib.as_ref().and_then(load_advapi);
        let sd = advapi.and_then(|a| build_security_descriptor(&kernel, &a));
        let Some(sd) = sd else {
            eprintln!("[pandia-neuf] instance unique : sécurité du mutex indisponible, fenêtre indépendante");
            return GateOutcome::run(items, None, Some("Sécurité de l'instance unique indisponible : ouverture dans une fenêtre séparée.".into()));
        };
        let sa = Some(sd).map(|sd| SecurityAttributes {
            length: std::mem::size_of::<SecurityAttributes>() as u32,
            security_descriptor: sd,
            inherit_handle: 0,
        });
        let mutex_name = wide(install::SINGLE_INSTANCE_MUTEX);
        let handle = unsafe {
            (kernel.create_mutex)(
                sa.as_ref().map_or(std::ptr::null(), |sa| sa as *const _),
                1, // propriétaire initial si création
                mutex_name.as_ptr(),
            )
        };
        // Erreur lue immédiatement : ALREADY_EXISTS dit si un
        // principal (ou un reste) tient déjà l'objet.
        let create_err = unsafe { (kernel.get_last_error)() };
        unsafe { (kernel.local_free)(sd) };
        let Some(mutex) = OwnedHandle::new(handle, kernel.close_handle) else {
            // Refus d'accès typique : instance principale
            // élevée (administrateur) ou objet squatté par un
            // autre compte. Fenêtre séparée, dite honnêtement
            // plutôt que silencieuse.
            eprintln!(
                "[pandia-neuf] instance unique : mutex impossible (code {create_err}), fenêtre indépendante"
            );
            return GateOutcome::run(
                items,
                None,
                Some("Instance déjà ouverte inaccessible (administrateur ou autre compte ?) : ouverture dans une fenêtre séparée.".into()),
            );
        };
        if create_err != ERROR_ALREADY_EXISTS {
            return become_primary(items, mutex, None);
        }
        // Objet existant : libre/abandonné = on reprend la
        // place ; tenu = principal vivant, on transmet.
        match unsafe { (kernel.wait_for_single_object)(mutex.get(), 0) } {
            WAIT_OBJECT_0 => return become_primary(items, mutex, None),
            WAIT_ABANDONED => {
                eprintln!("[pandia-neuf] instance unique : mutex abandonné repris");
                return become_primary(items, mutex, None);
            }
            WAIT_TIMEOUT => {}
            _ => {
                eprintln!("[pandia-neuf] instance unique : mutex illisible, fenêtre indépendante");
                return GateOutcome::run(items, None, None);
            }
        }
        let Some(message) = encode_bounded(&forward) else {
            eprintln!("[pandia-neuf] instance unique : demande trop grande pour le canal, fenêtre séparée");
            return GateOutcome::run(
                items,
                None,
                Some("Demande trop grande pour l'instance ouverte : ouverture dans une fenêtre séparée.".into()),
            );
        };
        let deadline = Instant::now() + Duration::from_millis(FORWARD_DEADLINE_MS);
        let mut logged: Vec<&'static str> = Vec::new();
        let mut first_attempt = true;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            // Pas de tentative qui ne pourrait pas recevoir
            // son accusé/retrait avant l'échéance : la demande
            // resterait en file pendant le repli (doublon).
            if !should_start_attempt(first_attempt, remaining) {
                break;
            }
            first_attempt = false;
            match forward_once(&kernel, &message, deadline) {
                ForwardAttempt::Accepted => return GateOutcome::forwarded(),
                ForwardAttempt::Retry(reason) => {
                    if !logged.contains(&reason) {
                        eprintln!("[pandia-neuf] instance unique : {reason}");
                        logged.push(reason);
                    }
                }
            }
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            if remaining == 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(remaining.min(300)));
        }
        // Échéance : le principal a pu fermer ou planter
        // entre-temps. Re-sonder le mutex avant tout repli :
        // libre/abandonné = devenir principal, pas de doublon.
        match unsafe { (kernel.wait_for_single_object)(mutex.get(), 0) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => {
                eprintln!("[pandia-neuf] instance unique : place reprise après attente");
                become_primary(items, mutex, None)
            }
            _ => match fallback_after_forward_failure(items.is_empty()) {
                ForwardFailureFallback::ExitQuietly => {
                    eprintln!("[pandia-neuf] instance unique : principal muet, simple focus abandonné sans fenêtre en double");
                    GateOutcome::forwarded()
                }
                ForwardFailureFallback::OpenOwnWindow => {
                    eprintln!("[pandia-neuf] instance unique : principal muet, fenêtre séparée pour ne pas perdre les fichiers");
                    GateOutcome::run(
                        items,
                        None,
                        Some("Pandia est déjà ouvert mais ne répond pas : ouverture dans une fenêtre séparée pour ne pas perdre le fichier.".into()),
                    )
                }
            },
        }
    }

    /// Libération du mutex à la fermeture propre, depuis le
    /// thread principal propriétaire. Échec = handle fermé
    /// quand même ; la fin du processus nettoie le reste.
    pub fn release_mutex(mutex_handle: usize) {
        if mutex_handle == 0 || mutex_handle == INVALID_HANDLE {
            return;
        }
        if let Ok(kernel_lib) = load_library("kernel32.dll") {
            if let Some(kernel) = load_kernel(&kernel_lib) {
                unsafe {
                    if (kernel.release_mutex)(mutex_handle as Handle) == 0 {
                        eprintln!(
                            "[pandia-neuf] instance unique : libération du mutex refusée (code {})",
                            (kernel.get_last_error)()
                        );
                    }
                    (kernel.close_handle)(mutex_handle as Handle);
                }
                return;
            }
        }
        eprintln!("[pandia-neuf] instance unique : mutex non libéré proprement");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn argument_nouvelle_fenetre_premiere_position_seulement() {
        let (bypass, rest) = extract_new_window_bypass(v(&[
            NEW_WINDOW_ARG, r"D:\a.mkv",
        ]));
        assert!(bypass);
        assert_eq!(rest, v(&[r"D:\a.mkv"]));
        // Ailleurs qu'en tête : aucun effet de contournement.
        let (bypass, rest) = extract_new_window_bypass(v(&[
            r"D:\a.mkv", NEW_WINDOW_ARG,
        ]));
        assert!(!bypass);
        assert_eq!(rest.len(), 2);
        // Quasi-argument : refusé, exact seulement.
        let (bypass, _) = extract_new_window_bypass(v(&[
            "--pandia-neuf-fenetre-supplementaire=1",
        ]));
        assert!(!bypass);
        assert_eq!(extract_new_window_bypass(Vec::new()), (false, Vec::new()));
    }

    #[test]
    fn validation_comme_lancement_et_chemins_absolus() {
        // Chemins construits via Path : même test sous
        // Windows et Linux (séparateurs/racines différents).
        let cwd = std::env::temp_dir().join("pandia-films-test");
        let ep2 = cwd.join("ep2.mp4").to_string_lossy().into_owned();
        let items = validated_launch_items(
            vec![
                "ep1.mkv".into(),
                ep2.clone(),
                "notes.txt".into(),
                "absent.mkv".into(),
                "https://exemple.test/flux".into(),
                "--fullscreen".into(),
                "EP1.MKV".into(),
            ],
            Some(&cwd),
            // L'existence reçoit le chemin absolutisé.
            |item| !item.ends_with("absent.mkv"),
        );
        // Relatif rendu absolu, doublon de casse écarté,
        // non-média/absent/option écartés, flux gardé.
        let paths: Vec<String> =
            items.iter().map(|i| i.path.clone()).collect();
        assert_eq!(
            paths,
            vec![
                cwd.join("ep1.mkv").to_string_lossy().into_owned(),
                ep2,
                "https://exemple.test/flux".into(),
            ]
        );
    }

    #[test]
    fn playlist_transmise_depliee_en_medias() {
        // Double-clic sur un .m3u (association Windows) ou
        // transmission à l'instance en cours : la liste se
        // déplie à sa place, chemins relatifs résolus
        // depuis son dossier, absent gardé grisé.
        let dir = std::env::temp_dir().join(format!(
            "pandia-neuf-playlist-transmise-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("ep1.mkv"), b"x").unwrap();
        std::fs::write(dir.join("ep2.mkv"), b"x").unwrap();
        std::fs::write(dir.join("liste.m3u"), concat!(
            "#EXTM3U\n#EXTINF:3723,Épisode un\nep1.mkv\n",
            "absent.mkv\n#EXTINF:-1,Épisode deux\nep2.mkv\n")).unwrap();
        let items = validated_launch_items(
            vec!["liste.m3u".into()],
            Some(&dir),
            |item| Path::new(item).is_file(),
        );
        let paths: Vec<String> =
            items.iter().map(|i| i.path.clone()).collect();
        assert_eq!(paths, vec![
            dir.join("ep1.mkv").to_string_lossy().into_owned(),
            dir.join("absent.mkv").to_string_lossy().into_owned(),
            dir.join("ep2.mkv").to_string_lossy().into_owned(),
        ]);
        // Titres et durées de la liste transmis avec les
        // médias, double-clic comme réception du canal ;
        // seul l'absent est marqué grisé.
        assert_eq!(items[0].title.as_deref(), Some("Épisode un"));
        assert_eq!(items[0].duration_secs, Some(3723.0));
        assert!(!items[0].missing);
        assert!(items[1].missing);
        assert_eq!(items[2].title.as_deref(), Some("Épisode deux"));
        assert_eq!(items[2].duration_secs, None);
        assert!(!items[2].missing);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn transmission_liste_origine_titres_relus_a_la_reception() {
        // La seconde invocation transmet la liste d'origine,
        // pas ses médias dépliés : l'instance ouverte la
        // revalide et relit titres et durées elle-même.
        let kept = v(&[r"D:\Films\liste.m3u", r"D:\Films\ep9.mkv"]);
        let expanded = vec![
            launch::LaunchItem {
                path: r"D:\Films\ep1.mkv".into(),
                title: Some("Épisode un".into()),
                duration_secs: Some(3723.0),
                group: None,
                source: None,
                logo: None,
                headers: launch::HttpHeaders::default(),
                missing: false,
            },
            launch::LaunchItem::new(r"D:\Films\ep9.mkv"),
        ];
        assert_eq!(forward_items(kept.clone(), &expanded), kept);
        // Sélection géante au-delà de la borne du canal :
        // repli sur les chemins dépliés bornés, titres
        // perdus mais aucun fichier, pas de fenêtre en double.
        let huge: Vec<String> = (0..=launch::MAX_LAUNCH_ITEMS)
            .map(|i| format!(r"D:\f{i}.mkv")).collect();
        assert_eq!(
            forward_items(huge, &expanded),
            v(&[r"D:\Films\ep1.mkv", r"D:\Films\ep9.mkv"]));
    }

    #[test]
    fn message_borne_jamais_tronque() {
        let ok = encode_bounded(&v(&[r"D:\Mes Films\été.mkv"])).unwrap();
        assert_eq!(
            install::decode_open_request(&ok),
            Some(v(&[r"D:\Mes Films\été.mkv"]))
        );
        // Vide = focus, encodable.
        assert!(encode_bounded(&[]).is_some());
        // Élément trop long : refus entier.
        let long = format!(r"D:\{}.mkv", "a".repeat(MAX_FORWARDED_ITEM_CHARS));
        assert_eq!(encode_bounded(&[long]), None);
        // Trop d'éléments : refus entier.
        let many: Vec<String> =
            (0..=launch::MAX_LAUNCH_ITEMS).map(|i| format!(r"D:\f{i}.mkv")).collect();
        assert_eq!(encode_bounded(&many), None);
        // Message total trop grand : refus entier.
        let big: Vec<String> = (0..100)
            .map(|i| format!(r"D:\{}\f{i}.mkv", "a".repeat(20_000)))
            .collect();
        assert_eq!(encode_bounded(&big), None);
        assert!(MAX_PIPE_MESSAGE_BYTES <= 2 * 1024 * 1024);
    }

    #[test]
    fn accuse_aller_retour_et_rejets() {
        for ack in [ForwardAck::Accepted, ForwardAck::Retry] {
            assert_eq!(decode_ack(encode_ack(ack).as_bytes()), Some(ack));
        }
        assert_eq!(decode_ack(b"PANDIA-NEUF/1 OK\r\n"), Some(ForwardAck::Accepted));
        assert_eq!(decode_ack(b"OK"), None);
        assert_eq!(decode_ack(b"PANDIA-NEUF/2 OK"), None);
        assert_eq!(decode_ack(&[0xff, 0xfe]), None);
        assert_eq!(decode_ack(b""), None);
    }

    #[test]
    fn meme_executable_casse_separateurs_verbatim() {
        assert!(same_exe_path(
            r"D:\dev\Pandia\pandia-neuf.exe",
            r"d:/DEV/pandia/PANDIA-NEUF.EXE"
        ));
        assert!(same_exe_path(
            r"\\?\D:\dev\pandia-neuf.exe",
            r"D:\dev\pandia-neuf.exe"
        ));
        assert!(!same_exe_path(
            r"D:\dev\pandia-neuf.exe",
            r"D:\autre\pandia-neuf.exe"
        ));
        assert!(same_exe_path(
            r"\\?\UNC\serveur\partage\pandia-neuf.exe",
            r"\\serveur\partage\pandia-neuf.exe"
        ));
        assert!(!same_exe_path("", r"D:\dev\pandia-neuf.exe"));
        assert!(!same_exe_path(r"D:\dev\pandia-neuf.exe", ""));
    }

    #[test]
    fn repli_sans_perte_sans_doublon_vide() {
        assert_eq!(
            fallback_after_forward_failure(false),
            ForwardFailureFallback::OpenOwnWindow
        );
        assert_eq!(
            fallback_after_forward_failure(true),
            ForwardFailureFallback::ExitQuietly
        );
        // Délais bornés et cohérents : l'accusé peut attendre
        // l'interface, l'échéance totale laisse réessayer.
        assert!(UI_ACK_WAIT_MS < FORWARD_DEADLINE_MS);
        assert!(FORWARD_DEADLINE_MS <= 30_000);
        // Un cycle accusé/retrait + marge écriture tient dans
        // l'échéance, et aucune tentative tardive ne laisse
        // une demande en file pendant le repli.
        assert!(FORWARD_DEADLINE_MS > UI_ACK_WAIT_MS + 2_500);
        assert!(should_start_attempt(true, 0));
        assert!(should_start_attempt(false, UI_ACK_WAIT_MS + 2_501));
        assert!(!should_start_attempt(false, UI_ACK_WAIT_MS + 2_500));
        assert!(!should_start_attempt(false, 0));
        assert!(should_write_before_deadline(UI_ACK_WAIT_MS + 2_501));
        assert!(!should_write_before_deadline(UI_ACK_WAIT_MS + 2_500));
        assert!(!should_write_before_deadline(0));
    }

    #[test]
    fn file_prise_en_charge_accuse_et_dedup() {
        let queue = Arc::new(SharedQueue::new());
        let now = Instant::now();
        let EnqueueOutcome::Queued { id, ack_rx } =
            queue.enqueue(42, 7, v(&[r"D:\a.mkv"]), now)
        else {
            panic!("demande mise en file attendue");
        };
        assert_eq!(queue.pending_len(), 1);
        let taken = queue.take_all(now);
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].items, v(&[r"D:\a.mkv"]));
        // Plus en file : retrait impossible, donc accusé.
        assert!(!queue.retract(id));
        taken.into_iter().next().unwrap().acknowledge();
        assert!(ack_rx.recv_timeout(Duration::from_millis(100)).is_ok());
        // Retransmission après accusé perdu : ré-accusée,
        // pas remise en file. Autre PID ou autre message : si.
        assert!(matches!(
            queue.enqueue(42, 7, v(&[r"D:\a.mkv"]), now),
            EnqueueOutcome::DuplicateAccepted
        ));
        assert_eq!(queue.pending_len(), 0);
        assert!(matches!(
            queue.enqueue(43, 7, v(&[r"D:\a.mkv"]), now),
            EnqueueOutcome::Queued { .. }
        ));
        // Fenêtre de déduplication écoulée : demande neuve.
        let later = now + Duration::from_millis(DEDUP_WINDOW_MS + 1);
        let _ = queue.take_all(later);
        assert!(matches!(
            queue.enqueue(42, 7, v(&[r"D:\a.mkv"]), later),
            EnqueueOutcome::Queued { .. }
        ));
    }

    #[test]
    fn file_retrait_avant_repli_et_borne() {
        let queue = Arc::new(SharedQueue::new());
        let now = Instant::now();
        let EnqueueOutcome::Queued { id, .. } =
            queue.enqueue(1, 1, v(&[r"D:\a.mkv"]), now)
        else {
            panic!("demande mise en file attendue");
        };
        // Délai d'interface écoulé : retrait = rien ne sera
        // ouvert côté principal, repli sans doublon.
        assert!(queue.retract(id));
        assert_eq!(queue.pending_len(), 0);
        assert!(queue.take_all(now).is_empty());
        // Borne dure de la file.
        for i in 0..MAX_PENDING_REQUESTS {
            assert!(matches!(
                queue.enqueue(2, i as u64, Vec::new(), now),
                EnqueueOutcome::Queued { .. }
            ));
        }
        assert!(matches!(
            queue.enqueue(2, 999, Vec::new(), now),
            EnqueueOutcome::Full
        ));
    }

    #[test]
    fn empreinte_stable_et_discriminante() {
        assert_eq!(
            payload_fingerprint(b"PANDIA-NEUF/1 OPEN\nD:\\a.mkv"),
            payload_fingerprint(b"PANDIA-NEUF/1 OPEN\nD:\\a.mkv")
        );
        assert_ne!(
            payload_fingerprint(b"D:\\a.mkv"),
            payload_fingerprint(b"D:\\b.mkv")
        );
    }

    #[test]
    fn garde_source_branchement_et_securite() {
        let main = include_str!("main.rs").replace("\r\n", "\n");
        let install_src = include_str!("install.rs").replace("\r\n", "\n");
        let here = include_str!("single_instance.rs").replace("\r\n", "\n");
        // Porte avant toute fenêtre : la seconde invocation
        // ne crée ni fenêtre ni fichiers partagés.
        let gate_at = main.find("single_instance::gate").expect("porte branchée");
        let app_at = main.find("App::new()").expect("fenêtre");
        assert!(gate_at < app_at, "porte avant App::new");
        // Nouvelle fenêtre explicite : argument interne posé
        // par spawn_new_window, avant le fichier/adresse.
        let spawn = main
            .split("fn spawn_new_window")
            .nth(1)
            .expect("spawn_new_window")
            .split("fn pick_and_spawn_new_window")
            .next()
            .unwrap();
        assert!(spawn.contains("NEW_WINDOW_ARG"), "bypass posé");
        // Jamais dans les associations : ni le plan registre,
        // ni la commande d'ouverture, ni la source install.
        assert!(!install_src.contains("NEW_WINDOW_ARG"));
        let exe = r"C:\Users\x\AppData\Local\Programs\PandiaNeuf\PandiaNeuf.exe";
        let icon = r"C:\Users\x\AppData\Local\Programs\PandiaNeuf\panda.ico";
        assert!(!install::open_command(exe).unwrap().contains(NEW_WINDOW_ARG));
        for entry in install::registry_plan(exe, icon).unwrap() {
            assert!(!entry.value.contains(NEW_WINDOW_ARG));
            assert!(!entry.key.contains(NEW_WINDOW_ARG));
        }
        // Canal : session locale, premier instance seulement,
        // clients distants rejetés, identité vérifiée des
        // deux côtés, protocole existant réutilisé.
        assert!(install::SINGLE_INSTANCE_MUTEX.starts_with(r"Local\"));
        assert!(here.contains("install::SINGLE_INSTANCE_MUTEX"));
        assert!(here.contains("install::SINGLE_INSTANCE_PIPE"));
        assert!(here.contains("FILE_FLAG_FIRST_PIPE_INSTANCE"));
        assert!(here.contains("PIPE_REJECT_REMOTE_CLIENTS"));
        assert!(here.contains("is_same_exe"));
        assert!(here.contains("install::decode_open_request"));
        assert!(here.contains("encode_bounded"));
        // Descripteur limité au seul utilisateur courant :
        // ni SYSTEM ni administrateurs dans le SDDL.
        assert!(!here.contains(&format!("GA;;;{}", "SY")));
        assert!(!here.contains(&format!("GA;;;{}", "BA")));
        // Premier plan cédé avant l'envoi, pas après
        // l'accusé (focus appelé pendant la prise en charge).
        let allow_at = here.find("allow_foreground(server_pid)").unwrap();
        let write_at = here[allow_at..].find("write_message(").unwrap();
        assert!(write_at > 0, "allow avant écriture");
        // Annulation E/S : achèvement attendu, jamais de
        // fuite de structure/tampon sous E/S en cours.
        assert!(!here.contains(&format!("mem::{}get(ov)", "for")));
        // Aucun mutex global, aucune exécution de commande
        // par ce module (chaînes construites pour ne pas
        // s'auto-détecter dans cette garde).
        assert!(!here.contains(&format!("{}bal\\", "Glo")));
        assert!(!here.contains(&format!("{}::new", "Command")));
        // Réception côté interface : file prise en charge,
        // focus, accusé.
        assert!(main.contains("take_all"), "minuterie de réception");
        assert!(main.contains("acknowledge()"), "accusé interface");
        assert!(main.contains("focus_window(&app)"), "retour premier plan");
    }
}
