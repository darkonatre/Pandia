//! Touches média Windows façon IINA : lecture/pause,
//! suivant, précédent et stop du clavier (ou du casque)
//! pilotent Pandia même fenêtre en arrière-plan, en
//! réutilisant les actions de menu existantes — aucune
//! action nouvelle, aucun asset Apple/IINA.
//!
//! Mécanisme : `RegisterHotKey` (user32) sur un thread
//! dédié avec sa boucle de messages, `MOD_NOREPEAT`
//! pour qu'une touche maintenue ne bascule pas la pause
//! en rafale. Les touches ne sont enregistrées que
//! pendant qu'un média est ouvert : sans média, à
//! l'état vide ou Pandia fermé, elles restent libres pour
//! les autres programmes (aucun vol de touche). La
//! désinscription est propre à la fermeture du média,
//! à la sortie de l'application et même si la boucle
//! de messages du thread échoue.
//!
//! Stop réutilise « Fichier > Fermer » (`fichier.fermer` :
//! lecture arrêtée, retour état vide, playlist conservée),
//! pas « Lecture > Arrêter » qui efface la playlist :
//! une touche globale ne doit pas détruire la liste.
//!
//! Limites honnêtes : `RegisterHotKey` est global par
//! nature — média ouvert dans Pandia, la touche va à
//! Pandia même si un autre lecteur est au premier plan.
//! Depuis le branchement SMTC (`smtc.rs`), ces hotkeys
//! ne sont que le repli quand l'overlay système est
//! indisponible : SMTC actif, ils sont désinscrits et
//! Windows arbitre entre lecteurs (anti double
//! bascule). Si un autre programme a déjà enregistré
//! une touche, celle-ci reste à lui, les autres
//! marchent, la notice le dit et un nouvel essai a lieu
//! toutes les 5 s tant que le média reste ouvert (deux
//! fenêtres Pandia avec média : la première gagne).
//! Hors Windows, le module est inerte : rien n'est
//! prétendu, aucune touche n'est interceptée.

use std::sync::mpsc::SyncSender;

/// Touche média reconnue. L'ordre de `ALL` est celui
/// des ids d'enregistrement et des libellés de notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
    Stop,
}

impl MediaKey {
    pub const ALL: [MediaKey; 4] = [
        MediaKey::PlayPause,
        MediaKey::Next,
        MediaKey::Previous,
        MediaKey::Stop,
    ];

    /// Code virtuel Windows documenté (winuser.h) :
    /// `VK_MEDIA_NEXT_TRACK` B0, `VK_MEDIA_PREV_TRACK`
    /// B1, `VK_MEDIA_STOP` B2, `VK_MEDIA_PLAY_PAUSE` B3.
    pub fn vk(self) -> u32 {
        match self {
            MediaKey::Next => 0xB0,
            MediaKey::Previous => 0xB1,
            MediaKey::Stop => 0xB2,
            MediaKey::PlayPause => 0xB3,
        }
    }

    /// Id `RegisterHotKey` du thread dédié (plage
    /// 0x0000–0xBFFF imposée sans fenêtre, ids propres
    /// au thread : aucun conflit entre programmes, seul
    /// le couple modificateurs+touche peut être pris).
    pub fn hotkey_id(self) -> i32 {
        match self {
            MediaKey::PlayPause => 1,
            MediaKey::Next => 2,
            MediaKey::Previous => 3,
            MediaKey::Stop => 4,
        }
    }

    /// Inverse de [`MediaKey::hotkey_id`] pour décoder
    /// `WM_HOTKEY` ; id inconnu = `None`, jamais deviné.
    pub fn from_hotkey_id(id: i32) -> Option<MediaKey> {
        MediaKey::ALL.iter().find(|k| k.hotkey_id() == id).copied()
    }

    /// Action de menu existante redispatchée telle
    /// quelle par l'interface (registre `actions.rs`,
    /// feuilles branchées) : zéro action nouvelle.
    pub fn menu_id(self) -> &'static str {
        match self {
            MediaKey::PlayPause => "lecture.pause",
            MediaKey::Next => "lecture.fichier_suivant",
            MediaKey::Previous => "lecture.fichier_precedent",
            // Fermer, pas Arrêter : la playlist survit.
            MediaKey::Stop => "fichier.fermer",
        }
    }

    pub fn label(self, lang_en: bool) -> &'static str {
        match (self, lang_en) {
            (MediaKey::PlayPause, false) => "lecture/pause",
            (MediaKey::Next, false) => "suivant",
            (MediaKey::Previous, false) => "précédent",
            (MediaKey::Stop, false) => "stop",
            (MediaKey::PlayPause, true) => "play/pause",
            (MediaKey::Next, true) => "next",
            (MediaKey::Previous, true) => "previous",
            (MediaKey::Stop, true) => "stop",
        }
    }
}

/// Décision pure à la réception d'une touche : l'id de
/// menu à dispatcher, ou `None` (inerte, rien dispatché).
/// Sans média : toujours inerte — couvre la course où
/// une touche déjà en file arrive après la fermeture du
/// média, avant la désinscription. Modale d'édition ou
/// de confirmation ouverte (rognage, delogo, suppression,
/// saisie de texte/adresse) : suivant/précédent/stop
/// sont ignorés pour ne pas changer de fichier sous une
/// édition en cours ; lecture/pause reste permise, elle
/// ne change ni fichier ni état d'édition.
pub fn decision(
    key: MediaKey,
    has_media: bool,
    modal_blocking: bool,
) -> Option<&'static str> {
    if !has_media {
        return None;
    }
    if modal_blocking && key != MediaKey::PlayPause {
        return None;
    }
    Some(key.menu_id())
}

/// Résultat d'une réconciliation, échecs distingués :
/// une touche refusée à l'enregistrement (déjà prise
/// par un autre programme) n'a rien à voir avec une
/// désinscription refusée (touche encore à nous, à
/// retenter) — la notice ne doit jamais confondre les
/// deux causes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReconcileOutcome {
    pub register_failed: Vec<MediaKey>,
    pub unregister_failed: Vec<MediaKey>,
}

/// Réconcilie l'enregistrement réel avec l'état voulu,
/// touche par touche : n'enregistre que les manquantes,
/// ne désinscrit que les présentes. Désinscription
/// refusée : la touche reste marquée enregistrée, car
/// elle est encore à nous — la réactiver ensuite sans
/// la ré-enregistrer est donc correct, et la prochaine
/// désactivation (ou la sortie) retentera la
/// désinscription au lieu de l'oublier en silence.
/// Les fermetures sont injectées : le thread Windows
/// passe `RegisterHotKey`/`UnregisterHotKey`, les tests
/// des faux compteurs.
pub fn reconcile(
    desired: bool,
    registered: &mut [bool; 4],
    mut register: impl FnMut(MediaKey) -> bool,
    mut unregister: impl FnMut(MediaKey) -> bool,
) -> ReconcileOutcome {
    let mut outcome = ReconcileOutcome::default();
    for (slot, key) in registered.iter_mut().zip(MediaKey::ALL) {
        match (desired, *slot) {
            (true, false) => {
                if register(key) {
                    *slot = true;
                } else {
                    outcome.register_failed.push(key);
                }
            }
            (false, true) => {
                if unregister(key) {
                    *slot = false;
                } else {
                    outcome.unregister_failed.push(key);
                }
            }
            _ => {}
        }
    }
    outcome
}

/// Délai avant de retenter les touches refusées tant
/// que le média reste ouvert (l'autre programme, ou la
/// première fenêtre Pandia, a pu les libérer).
pub const RETRY_AFTER_MS: u64 = 5_000;

/// Nouvel essai dû ? Au moins un échec à retenter
/// (enregistrement refusé média ouvert, ou
/// désinscription refusée média fermé) et délai écoulé :
/// pas de boucle d'enregistrement à chaque cycle
/// d'interface.
pub fn should_retry(failed: usize, since_attempt_ms: u64) -> bool {
    failed > 0 && since_attempt_ms >= RETRY_AFTER_MS
}

/// Annoncer cet ensemble d'échecs ? Une seule fois par
/// ensemble : le nouvel essai toutes les 5 s avec le
/// même conflit durable ne re-notifie pas, seul un
/// ensemble différent (touche libérée ou nouvellement
/// prise) mérite une nouvelle notice.
pub fn should_notice(failed: &[MediaKey], last_noticed: &[MediaKey]) -> bool {
    !failed.is_empty() && failed != last_noticed
}

/// Synchronisation encore en attente ? L'état réel du
/// thread ne correspond pas à l'état désiré et aucun
/// échec connu ne l'explique : la demande
/// d'enregistrement/désinscription a été perdue en
/// route (post refusé) ou pas encore traitée.
/// L'interface la réémet alors, au lieu de croire la
/// synchronisation faite. Un échec connu (touche prise,
/// désinscription refusée) n'est pas « en attente » :
/// il suit le nouvel essai borné à 5 s.
pub fn sync_pending(
    desired: bool,
    registered: [bool; 4],
    register_failed: &[MediaKey],
    unregister_failed: &[MediaKey],
) -> bool {
    MediaKey::ALL.iter().enumerate().any(|(i, key)| {
        if desired {
            !registered[i] && !register_failed.contains(key)
        } else {
            registered[i] && !unregister_failed.contains(key)
        }
    })
}

/// Délai avant réémission d'une synchronisation en
/// attente : assez long pour laisser le thread traiter
/// la première demande, assez court pour qu'une touche
/// perdue à l'ouverture du média revienne vite.
pub const PENDING_RETRY_MS: u64 = 500;

/// Issue d'un `PostThreadMessageW` vers le thread
/// dédié, d'après son retour et `GetLastError` :
/// thread disparu (`ERROR_INVALID_THREAD_ID` 1444) =
/// indisponibilité réelle à annoncer ; file pleine
/// (`ERROR_NOT_ENOUGH_QUOTA` 1816) ou autre refus =
/// demande perdue mais thread vivant, à réémettre via
/// [`sync_pending`] sans annoncer une mort fausse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostOutcome {
    Posted,
    ThreadGone,
    Lost,
}

pub fn post_outcome(posted: bool, last_error: u32) -> PostOutcome {
    match (posted, last_error) {
        (true, _) => PostOutcome::Posted,
        (false, 1444) => PostOutcome::ThreadGone,
        (false, _) => PostOutcome::Lost,
    }
}

/// Notice si le thread des touches est mort ou n'a pas
/// démarré : les touches média ne pilotent alors pas
/// Pandia, le dire plutôt que laisser croire le
/// contraire. `failure_notice` reste réservée aux
/// touches prises par un autre programme.
pub fn unavailable_notice(lang_en: bool) -> &'static str {
    if lang_en {
        "Media keys unavailable: they will not control Pandia this time."
    } else {
        "Touches média indisponibles : elles ne piloteront pas Pandia cette fois."
    }
}

/// Notice honnête des touches refusées : dit lesquelles
/// et que le reste marche, sans prétendre le contraire.
/// `None` sans échec (rien à annoncer).
pub fn failure_notice(failed: &[MediaKey], lang_en: bool) -> Option<String> {
    if failed.is_empty() {
        return None;
    }
    let labels: Vec<&str> = failed.iter().map(|k| k.label(lang_en)).collect();
    let joined = labels.join(", ");
    Some(if lang_en {
        format!(
            "Media key(s) already used by another program: {joined}. \
             The other media keys still control Pandia."
        )
    } else {
        format!(
            "Touche(s) média déjà prise(s) par un autre programme : {joined}. \
             Les autres touches média pilotent toujours Pandia."
        )
    })
}

/// État d'enregistrement partagé thread → interface :
/// touches réellement enregistrées et échecs du dernier
/// essai. L'interface le relit pour la notice et le
/// nouvel essai ; elle ne devine jamais un succès.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaKeysStatus {
    pub registered: [bool; 4],
    /// Échecs d'enregistrement du dernier essai (touches
    /// prises par un autre programme) : seuls eux
    /// alimentent la notice « déjà prise(s) ».
    pub failed: Vec<MediaKey>,
    /// Désinscriptions refusées : touches encore à nous
    /// après fermeture du média, retentées toutes les
    /// 5 s et à la sortie, jamais annoncées comme prises
    /// par un autre programme.
    pub stuck: Vec<MediaKey>,
    /// Thread dédié vivant. Faux = mort ou jamais
    /// démarré : l'interface annonce l'indisponibilité
    /// au lieu de croire les touches actives.
    pub alive: bool,
    /// Numéro du dernier essai terminé sur le thread :
    /// l'interface attend qu'il avance avant d'annoncer
    /// un échec, pour ne pas relire l'état périmé de
    /// l'épisode précédent juste après avoir posté la
    /// demande d'enregistrement.
    pub seq: u64,
}

/// Contrôleur des touches média. `start` lance le
/// thread dédié sous Windows (inerte ailleurs) ;
/// `set_enabled` suit la présence d'un média ;
/// `shutdown` désinscrit tout et joint le thread.
/// Le `Drop` fait le même ménage si l'appelant oublie.
pub struct MediaKeys {
    #[cfg(windows)]
    inner: Option<win::Inner>,
    status: std::sync::Arc<std::sync::Mutex<MediaKeysStatus>>,
    // Hors Windows, le canal n'est jamais alimenté :
    // gardé pour une signature unique des deux côtés.
    #[cfg(not(windows))]
    _sender: SyncSender<MediaKey>,
}

impl MediaKeys {
    /// Démarre le thread et attend que sa file de
    /// messages existe (sinon le premier
    /// `PostThreadMessage` serait perdu en silence).
    /// Échec de démarrage = contrôleur inerte, état
    /// vide honnête, jamais de panique au lancement.
    pub fn start(sender: SyncSender<MediaKey>) -> MediaKeys {
        let status = std::sync::Arc::new(std::sync::Mutex::new(
            MediaKeysStatus::default(),
        ));
        #[cfg(windows)]
        {
            let inner = win::start(sender, status.clone());
            MediaKeys { inner, status }
        }
        #[cfg(not(windows))]
        {
            MediaKeys { status, _sender: sender }
        }
    }

    /// Média ouvert ou fermé : enregistre ou désinscrit
    /// les quatre touches sur le thread dédié. Idempotent
    /// côté thread (`reconcile`) : rappeler avec `true`
    /// retente seulement les touches manquantes.
    pub fn set_enabled(&mut self, enabled: bool) {
        #[cfg(windows)]
        if let Some(inner) = &self.inner {
            // Thread disparu : marquer l'état pour que
            // l'interface annonce l'indisponibilité.
            // Demande seulement perdue (file pleine) :
            // thread vivant, l'interface réémettra via
            // `sync_pending`, aucune mort fausse annoncée.
            if inner.set_enabled(enabled) == PostOutcome::ThreadGone {
                let mut slot =
                    self.status.lock().unwrap_or_else(|e| e.into_inner());
                slot.alive = false;
            }
        }
        #[cfg(not(windows))]
        let _ = enabled;
    }

    /// Touches média réellement branchées sur cette
    /// plateforme ? Hors Windows, inerte assumé : pas de
    /// notice d'indisponibilité pour une fonction qui
    /// n'y est pas prétendue.
    pub fn supported(&self) -> bool {
        cfg!(windows)
    }

    /// Dernier état connu du thread (copie courte,
    /// verrou tolérant au poison : un panic passé ne
    /// doit pas en provoquer un nouveau ici).
    pub fn status(&self) -> MediaKeysStatus {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Désinscription propre puis fin du thread, avant
    /// toute sauvegarde de fermeture : les touches sont
    /// libérées même si la suite de la sortie traîne.
    /// Idempotent.
    pub fn shutdown(&mut self) {
        #[cfg(windows)]
        if let Some(inner) = self.inner.take() {
            if !inner.shutdown() {
                // Arrêt non confirmé (file du thread pleine
                // persistante) : dit dans le journal, jamais
                // présenté comme un arrêt propre. Le
                // processus se termine juste après et
                // Windows libère alors les touches.
                eprintln!(
                    "[pandia-neuf] touches média : arrêt du thread non confirmé, libération à la fin du processus"
                );
            }
        }
    }
}

impl Drop for MediaKeys {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(windows)]
mod win {
    use super::{reconcile, MediaKey, MediaKeysStatus};
    use std::sync::mpsc::{sync_channel, SyncSender};
    use std::sync::{Arc, Mutex};

    // Constantes documentées (winuser.h).
    const WM_HOTKEY: u32 = 0x0312;
    const WM_APP: u32 = 0x8000;
    const MSG_SET_ENABLED: u32 = WM_APP + 1;
    const MSG_STOP: u32 = WM_APP + 2;
    const MOD_NOREPEAT: u32 = 0x4000;
    const PM_NOREMOVE: u32 = 0x0000;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: i32,
        y: i32,
    }

    /// `MSG` documentée, `l_private` compris : 48 octets
    /// en 64 bits, 32 en 32 bits, verrouillé à la
    /// compilation pour ne jamais passer un tampon trop
    /// petit à `GetMessageW`.
    #[repr(C)]
    struct Msg {
        hwnd: *mut std::ffi::c_void,
        message: u32,
        wparam: usize,
        lparam: isize,
        time: u32,
        pt: Point,
        l_private: u32,
    }
    const _: () = assert!(
        std::mem::size_of::<Msg>()
            == if cfg!(target_pointer_width = "64") { 48 } else { 32 }
    );

    #[link(name = "user32")]
    extern "system" {
        fn RegisterHotKey(
            hwnd: *mut std::ffi::c_void,
            id: i32,
            modifiers: u32,
            vk: u32,
        ) -> i32;
        fn UnregisterHotKey(hwnd: *mut std::ffi::c_void, id: i32) -> i32;
        fn GetMessageW(
            msg: *mut Msg,
            hwnd: *mut std::ffi::c_void,
            min: u32,
            max: u32,
        ) -> i32;
        fn PeekMessageW(
            msg: *mut Msg,
            hwnd: *mut std::ffi::c_void,
            min: u32,
            max: u32,
            remove: u32,
        ) -> i32;
        fn PostThreadMessageW(
            thread_id: u32,
            message: u32,
            wparam: usize,
            lparam: isize,
        ) -> i32;
    }
    extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetLastError() -> u32;
    }

    pub struct Inner {
        thread_id: u32,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    impl Inner {
        pub fn set_enabled(&self, enabled: bool) -> super::PostOutcome {
            // Sûr : message de thread sans pointeur, la
            // file existe depuis la poignée de main de
            // démarrage. L'issue distingue thread disparu
            // et demande perdue (voir `post_outcome`) ;
            // l'appelant marque l'état en conséquence,
            // rien n'est prétendu.
            let posted = unsafe {
                PostThreadMessageW(
                    self.thread_id,
                    MSG_SET_ENABLED,
                    usize::from(enabled),
                    0,
                ) != 0
            };
            let error = if posted { 0 } else { unsafe { GetLastError() } };
            super::post_outcome(posted, error)
        }

        /// `true` si le thread est joint (arrêt posté
        /// ou thread déjà fini), `false` si détaché
        /// faute de pouvoir poster l'arrêt.
        pub fn shutdown(mut self) -> bool {
            // Sûr : même message sans pointeur que
            // ci-dessus. On ne joint que si l'arrêt a pu
            // être posté ; sinon le thread est détaché
            // plutôt que de bloquer la sortie — le
            // processus se termine et Windows libère de
            // toute façon les touches du processus.
            // Post d'arrêt retenté brièvement si la file
            // est pleine : le thread la draine en
            // traitant ses messages, l'arrêt finit par
            // passer au lieu d'être perdu. Borne 50 ×
            // 10 ms, seulement dans ce cas pathologique ;
            // le cas nominal poste du premier coup.
            let mut posted = false;
            for attempt in 0..50 {
                posted = unsafe {
                    PostThreadMessageW(self.thread_id, MSG_STOP, 0, 0) != 0
                };
                // Thread disparu (1444) : inutile de
                // retenter, on joint directement.
                let gone = !posted
                    && super::post_outcome(false, unsafe { GetLastError() })
                        == super::PostOutcome::ThreadGone;
                if posted
                    || gone
                    || self.handle.as_ref().map(|h| h.is_finished()).unwrap_or(true)
                {
                    break;
                }
                if attempt + 1 < 50 {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            // Joint si l'arrêt est parti, ou si le thread
            // est déjà fini (post refusé parce qu'il
            // n'existe plus : le joindre ne bloque pas).
            // Reste le cas file pleine persistante : thread
            // détaché plutôt que sortie bloquée, le
            // processus se termine et Windows libère les
            // touches du processus.
            let finished =
                self.handle.as_ref().map(|h| h.is_finished()).unwrap_or(true);
            if posted || finished {
                if let Some(handle) = self.handle.take() {
                    let _ = handle.join();
                }
                true
            } else {
                false
            }
        }
    }

    pub fn start(
        sender: SyncSender<MediaKey>,
        status: Arc<Mutex<MediaKeysStatus>>,
    ) -> Option<Inner> {
        // Vivant dès avant le spawn : `alive == false`
        // ne signifie alors que mort ou échec réel,
        // jamais « pas encore démarré » relu trop tôt.
        status.lock().unwrap_or_else(|e| e.into_inner()).alive = true;
        let (ready_tx, ready_rx) = sync_channel::<u32>(1);
        let status_thread = status.clone();
        let handle = match std::thread::Builder::new()
            .name("pandia-media-keys".into())
            .spawn(move || run(sender, status_thread, ready_tx))
        {
            Ok(handle) => handle,
            Err(_) => {
                status.lock().unwrap_or_else(|e| e.into_inner()).alive = false;
                return None;
            }
        };
        // Attend la file de messages du thread. Si le
        // thread meurt avant (émetteur lâché), contrôleur
        // inerte et handle joint tout de suite.
        // Attente bornée : un thread empêché de démarrer
        // (injection AV, desktop heap) ne doit jamais
        // geler le lancement avant app.run (fenêtre
        // blanche du 20 déc. 2026). Timeout = contrôleur
        // inerte journalisé, handle détaché sans join
        // bloquant ; le thread, s'il démarre tard, boucle
        // sans touches enregistrées et mourra au quit.
        match ready_rx.recv_timeout(std::time::Duration::from_secs(2)) {
            Ok(thread_id) => Some(Inner { thread_id, handle: Some(handle) }),
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                let _ = handle.join();
                status.lock().unwrap_or_else(|e| e.into_inner()).alive = false;
                None
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                eprintln!("[pandia-neuf] touches média : thread muet après 2 s, contrôleur inerte");
                status.lock().unwrap_or_else(|e| e.into_inner()).alive = false;
                None
            }
        }
    }

    fn publish(
        status: &Mutex<MediaKeysStatus>,
        registered: [bool; 4],
        outcome: super::ReconcileOutcome,
        alive: bool,
    ) {
        let mut slot = status.lock().unwrap_or_else(|e| e.into_inner());
        slot.registered = registered;
        slot.failed = outcome.register_failed;
        slot.stuck = outcome.unregister_failed;
        slot.alive = alive;
        slot.seq = slot.seq.wrapping_add(1);
    }

    fn run(
        sender: SyncSender<MediaKey>,
        status: Arc<Mutex<MediaKeysStatus>>,
        ready_tx: SyncSender<u32>,
    ) {
        let mut msg = Msg {
            hwnd: std::ptr::null_mut(),
            message: 0,
            wparam: 0,
            lparam: 0,
            time: 0,
            pt: Point { x: 0, y: 0 },
            l_private: 0,
        };
        // Force la création de la file de messages avant
        // d'annoncer le thread : sans cela, un
        // PostThreadMessage précoce serait perdu.
        // Sûr : tampon MSG de la forme documentée,
        // PM_NOREMOVE ne retire rien.
        unsafe {
            PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
            let _ = ready_tx.send(GetCurrentThreadId());
        }
        drop(ready_tx);

        let mut registered = [false; 4];
        // Garde anti-panic : même si la boucle paniquait,
        // on tombe dans la désinscription finale ci-dessous
        // au lieu de mourir touches encore enregistrées.
        // AssertUnwindSafe assumé : l'état partagé relu
        // après (`registered`) reste cohérent touche par
        // touche, chaque slot n'est muté qu'après le
        // retour de l'appel système correspondant.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            loop {
                // Sûr : même tampon documenté ; hwnd nul =
                // messages du thread, dont WM_HOTKEY des
                // touches enregistrées sans fenêtre.
                let got = unsafe {
                    GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0)
                };
                // 0 = WM_QUIT, -1 = erreur : dans les deux
                // cas on sort par la désinscription ci-dessous.
                if got <= 0 {
                    break;
                }
                match msg.message {
                    WM_HOTKEY => {
                        if let Some(key) = i32::try_from(msg.wparam)
                            .ok()
                            .and_then(MediaKey::from_hotkey_id)
                        {
                            // Canal borné côté interface :
                            // interface gelée ou rafale, on
                            // lâche la touche plutôt que
                            // d'empiler des sauts périmés.
                            let _ = sender.try_send(key);
                        }
                    }
                    MSG_SET_ENABLED => {
                        let outcome = reconcile(
                            msg.wparam != 0,
                            &mut registered,
                            |key| unsafe {
                                RegisterHotKey(
                                    std::ptr::null_mut(),
                                    key.hotkey_id(),
                                    MOD_NOREPEAT,
                                    key.vk(),
                                ) != 0
                            },
                            |key| unsafe {
                                UnregisterHotKey(
                                    std::ptr::null_mut(),
                                    key.hotkey_id(),
                                ) != 0
                            },
                        );
                        publish(&status, registered, outcome, true);
                    }
                    MSG_STOP => break,
                    _ => {}
                }
            }
        }));
        // Sortie propre quelle qu'en soit la cause (arrêt
        // demandé, WM_QUIT, erreur, panic rattrapé) :
        // désinscrire tout ce qui reste avant de mourir,
        // pour ne jamais garder une touche en otage, et
        // publier `alive = false` pour que l'interface
        // annonce l'indisponibilité si un média est encore
        // ouvert.
        let outcome = reconcile(
            false,
            &mut registered,
            |_| false,
            |key| unsafe {
                UnregisterHotKey(std::ptr::null_mut(), key.hotkey_id()) != 0
            },
        );
        publish(&status, registered, outcome, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn codes_et_ids_windows_documentes() {
        // VK_MEDIA_* de winuser.h, ids de thread distincts
        // dans la plage sans fenêtre, aller-retour exact.
        assert_eq!(MediaKey::Next.vk(), 0xB0);
        assert_eq!(MediaKey::Previous.vk(), 0xB1);
        assert_eq!(MediaKey::Stop.vk(), 0xB2);
        assert_eq!(MediaKey::PlayPause.vk(), 0xB3);
        let mut ids: Vec<i32> = MediaKey::ALL.iter().map(|k| k.hotkey_id()).collect();
        assert!(ids.iter().all(|id| (0..=0xBFFF).contains(id)));
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 4);
        for key in MediaKey::ALL {
            assert_eq!(MediaKey::from_hotkey_id(key.hotkey_id()), Some(key));
        }
        for inconnu in [0, 5, -1, 0xBFFF] {
            assert_eq!(MediaKey::from_hotkey_id(inconnu), None);
        }
    }

    #[test]
    fn actions_existantes_branchees_zero_nouvelle() {
        // Chaque touche redispatch une feuille branchée du
        // registre des menus : aucune action nouvelle,
        // aucun id mort. Stop = fermer (playlist gardée),
        // jamais arrêter (playlist effacée).
        use crate::actions::{classify_menu_id, MenuActionClass};
        for key in MediaKey::ALL {
            assert_eq!(
                classify_menu_id(key.menu_id()),
                Some(MenuActionClass::Branchee),
                "{key:?} -> {}",
                key.menu_id()
            );
        }
        assert_eq!(MediaKey::Stop.menu_id(), "fichier.fermer");
        assert_ne!(MediaKey::Stop.menu_id(), "lecture.arreter");
        // Quatre actions distinctes, pas de doublon.
        let mut ids: Vec<&str> = MediaKey::ALL.iter().map(|k| k.menu_id()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), 4);
    }

    #[test]
    fn inerte_sans_media_et_modale_protegee() {
        // Sans média : rien, même touche déjà en file
        // après fermeture (course désinscription).
        for key in MediaKey::ALL {
            assert_eq!(decision(key, false, false), None);
            assert_eq!(decision(key, false, true), None);
        }
        // Média ouvert, pas de modale : les quatre agissent.
        for key in MediaKey::ALL {
            assert_eq!(decision(key, true, false), Some(key.menu_id()));
        }
        // Modale d'édition/confirmation : pause permise,
        // changement de fichier et stop ignorés.
        assert_eq!(
            decision(MediaKey::PlayPause, true, true),
            Some("lecture.pause")
        );
        for key in [MediaKey::Next, MediaKey::Previous, MediaKey::Stop] {
            assert_eq!(decision(key, true, true), None, "{key:?}");
        }
    }

    #[test]
    fn reconcile_enregistre_desinscrit_et_retente() {
        let appels = RefCell::new(Vec::new());
        let mut registered = [false; 4];
        // Tout libre : les quatre enregistrées, aucun échec.
        let outcome = reconcile(
            true,
            &mut registered,
            |k| { appels.borrow_mut().push(("reg", k)); true },
            |k| { appels.borrow_mut().push(("unreg", k)); true },
        );
        assert_eq!(outcome, ReconcileOutcome::default());
        assert_eq!(registered, [true; 4]);
        // Idempotent : rappeler ne ré-enregistre rien.
        appels.borrow_mut().clear();
        let outcome = reconcile(
            true,
            &mut registered,
            |k| { appels.borrow_mut().push(("reg", k)); true },
            |_| true,
        );
        assert_eq!(outcome, ReconcileOutcome::default());
        assert!(appels.borrow().is_empty());
        // Fermeture du média : tout désinscrit.
        let outcome = reconcile(
            false,
            &mut registered,
            |_| true,
            |k| { appels.borrow_mut().push(("unreg", k)); true },
        );
        assert_eq!(outcome, ReconcileOutcome::default());
        assert_eq!(registered, [false; 4]);
        assert_eq!(appels.borrow().len(), 4);
    }

    #[test]
    fn touche_prise_partielle_puis_liberee() {
        // Un autre programme tient « suivant » : les trois
        // autres marchent, l'échec est dit, et le nouvel
        // essai ne retente que la manquante une fois
        // libérée.
        let mut registered = [false; 4];
        let outcome = reconcile(
            true,
            &mut registered,
            |k| k != MediaKey::Next,
            |_| true,
        );
        assert_eq!(outcome.register_failed, vec![MediaKey::Next]);
        assert!(outcome.unregister_failed.is_empty());
        assert_eq!(registered, [true, false, true, true]);
        let retentes = RefCell::new(Vec::new());
        let outcome = reconcile(
            true,
            &mut registered,
            |k| { retentes.borrow_mut().push(k); true },
            |_| true,
        );
        assert_eq!(outcome, ReconcileOutcome::default());
        assert_eq!(*retentes.borrow(), vec![MediaKey::Next]);
        assert_eq!(registered, [true; 4]);
    }

    #[test]
    fn desinscription_refusee_jamais_oubliee() {
        // UnregisterHotKey refuse : la touche reste marquée
        // et l'échec remonte, pour retenter à la prochaine
        // fermeture/sortie au lieu de la garder en otage
        // en silence.
        let mut registered = [true; 4];
        let outcome = reconcile(
            false,
            &mut registered,
            |_| true,
            |k| k != MediaKey::Stop,
        );
        assert_eq!(outcome.unregister_failed, vec![MediaKey::Stop]);
        assert!(outcome.register_failed.is_empty(), "désinscription refusée jamais annoncée comme touche prise");
        assert_eq!(registered, [false, false, false, true]);
        // Réactivation média rouvert : stop encore à nous,
        // aucun ré-enregistrement tenté (il échouerait
        // « déjà prise » par nous-mêmes), les autres
        // reviennent.
        let retentes = RefCell::new(Vec::new());
        let outcome = reconcile(
            true,
            &mut registered,
            |k| { retentes.borrow_mut().push(k); true },
            |_| true,
        );
        assert_eq!(outcome, ReconcileOutcome::default());
        assert!(!retentes.borrow().contains(&MediaKey::Stop));
        assert_eq!(registered, [true; 4]);
        // Fermeture suivante : désinscription retentée.
        let outcome = reconcile(false, &mut registered, |_| true, |_| true);
        assert_eq!(outcome, ReconcileOutcome::default());
        assert_eq!(registered, [false; 4]);
    }

    #[test]
    fn nouvel_essai_borne_et_notice_honnete() {
        assert!(!should_retry(0, 60_000), "aucun échec, aucun essai");
        assert!(!should_retry(1, RETRY_AFTER_MS - 1));
        assert!(should_retry(1, RETRY_AFTER_MS));
        // Notice une fois par ensemble : même conflit
        // durable retenté toutes les 5 s, pas de spam ;
        // ensemble différent, nouvelle notice.
        assert!(should_notice(&[MediaKey::Next], &[]));
        assert!(!should_notice(&[MediaKey::Next], &[MediaKey::Next]));
        assert!(should_notice(
            &[MediaKey::Next, MediaKey::Stop],
            &[MediaKey::Next]
        ));
        assert!(!should_notice(&[], &[MediaKey::Next]));
        // Synchronisation perdue détectée, échec connu
        // non confondu avec une demande en attente.
        assert!(sync_pending(true, [false; 4], &[], &[]));
        assert!(!sync_pending(true, [true; 4], &[], &[]));
        assert!(!sync_pending(
            true,
            [true, false, true, true],
            &[MediaKey::Next],
            &[]
        ));
        assert!(sync_pending(false, [true; 4], &[], &[]));
        assert!(!sync_pending(false, [false; 4], &[], &[]));
        assert!(!sync_pending(
            false,
            [false, false, false, true],
            &[],
            &[MediaKey::Stop]
        ));
        // PostThreadMessage : thread disparu distingué de
        // la file pleine (demande perdue, thread vivant).
        assert_eq!(post_outcome(true, 0), PostOutcome::Posted);
        assert_eq!(post_outcome(true, 1444), PostOutcome::Posted);
        assert_eq!(post_outcome(false, 1444), PostOutcome::ThreadGone);
        assert_eq!(post_outcome(false, 1816), PostOutcome::Lost);
        assert_eq!(post_outcome(false, 0), PostOutcome::Lost);
        // Thread mort : notice distincte, jamais « prise
        // par un autre programme ».
        assert!(unavailable_notice(false).contains("indisponibles"));
        assert!(!unavailable_notice(false).contains("autre programme"));
        assert!(unavailable_notice(true).contains("unavailable"));
        assert_eq!(failure_notice(&[], false), None);
        let notice = failure_notice(&[MediaKey::Next], false).unwrap();
        assert!(notice.contains("suivant"), "{notice}");
        assert!(notice.contains("autre programme"), "{notice}");
        assert!(notice.contains("toujours Pandia"), "{notice}");
        let notice_en =
            failure_notice(&[MediaKey::PlayPause, MediaKey::Stop], true).unwrap();
        assert!(notice_en.contains("play/pause, stop"), "{notice_en}");
    }

    #[test]
    fn controleur_inerte_sans_panique() {
        // Démarrage, bascules et arrêt répétés : jamais de
        // panique, état lisible. Hors Windows tout est
        // inerte et l'état reste vide, honnêtement.
        let (tx, _rx) = std::sync::mpsc::sync_channel(16);
        let mut keys = MediaKeys::start(tx);
        keys.set_enabled(true);
        keys.set_enabled(false);
        keys.shutdown();
        keys.shutdown();
        #[cfg(not(windows))]
        assert_eq!(keys.status(), MediaKeysStatus::default());
    }

    #[test]
    fn garde_source_enregistrement_conditionnel() {
        // Le branchement interface ne doit jamais devenir
        // un enregistrement permanent : activation liée à
        // has_media, décision pure avant dispatch des ids
        // existants, arrêt avant les sauvegardes de sortie.
        let main = include_str!("main.rs").replace("\r\n", "\n");
        for requis in [
            "pandia_neuf::media_keys::MediaKeys::start(",
            "pandia_neuf::media_keys::decision(",
            "set_enabled(desired)",
            "media_keys.borrow_mut().shutdown();",
        ] {
            assert!(main.contains(requis), "branchement absent : {requis}");
        }
        // Aucun id média inventé dans main.rs : seuls les
        // ids de menu existants sont dispatchés, via le
        // dispatch partagé.
        assert!(main.contains("dispatch_menu(id.to_string())"));
    }
}
