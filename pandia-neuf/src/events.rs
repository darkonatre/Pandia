//! Événements libmpv -> interface : canal borné, coalescence
//! des valeurs fréquentes (temps/volume), critiques jamais
//! perdues. Aucun polling.

use std::collections::VecDeque;

/// Raison de fin de fichier (`mpv_end_file_reason`, client.h).
/// Distingue surtout la fin naturelle (`Eof` : marquer terminé,
/// avancer dans la playlist) de l'arrêt demandé (`Stop`/`Quit` :
/// ne pas marquer terminé). `Redirect` est interne à mpv (le
/// fichier remplacé par un autre, ex. playlist enchaînée par
/// mpv lui-même) : l'interface ne doit pas fermer le lecteur.
/// `Unknown` garde le code brut d'une raison future/inconnue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndFileReason {
    Eof,
    Stop,
    Quit,
    Error,
    Redirect,
    Unknown(i32),
}

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerEvent {
    Position(f64),
    Duration(f64),
    Paused(bool),
    Muted(bool),
    Volume(f64),
    Speed(f64),
    Title(String),
    /// Index courant dans la playlist mpv (`playlist-pos`).
    /// `-1` = aucun élément courant (rien chargé / arrêté).
    PlaylistPos(i64),
    /// Chemin ou URL du fichier courant (`path`), tel que mpv
    /// le connaît. Non émis quand la propriété est indisponible
    /// (aucun fichier) : pas de `Path("")` de nettoyage, c'est
    /// `EndFile` qui signale la fin.
    Path(String),
    FileLoaded,
    /// Fin de fichier avec sa raison. En cas d'erreur de
    /// lecture, un `Error` explicatif est émis juste avant
    /// `EndFile(EndFileReason::Error)` (comportement historique
    /// de l'événement `Error` préservé).
    EndFile(EndFileReason),
    /// Fin du dernier élément de la liste (`eof-reached`) :
    /// avec `keep-open=yes`, libmpv se met en pause sur la
    /// dernière image sans jamais émettre `EndFile`.
    EofReached(bool),
    Error(String),
    FrameDrops(i64),
    /// Secondes déjà tamponnées en avance
    /// (`demuxer-cache-duration`) : zone tampon de la
    /// progression, flux réseau seulement à l'affichage.
    Buffered(f64),
    /// Périphérique de sortie courant (`audio-device`
    /// observé) : `Some(nom)` ou `None` si libmpv signale
    /// la propriété indisponible (format NONE). Sert au
    /// rafraîchissement en direct de la coche du menu
    /// Audio > Périphérique de sortie, menu ouvert compris.
    AudioDeviceChanged(Option<String>),
    /// Liste des périphériques (`audio-device-list`
    /// observé), maps `name`/`description` déjà copiées
    /// hors du nœud libmpv : `None` si indisponible ou de
    /// forme inattendue (l'appelant garde alors la liste
    /// précédente plutôt que de vider le menu).
    AudioDeviceListChanged(Option<Vec<Vec<(String, String)>>>),
}

impl PlayerEvent {
    /// Valeur remplaçable par une plus récente du même type
    /// tant qu'elle est encore en file : seule la dernière
    /// compte. `PlaylistPos`/`Path` et les périphériques
    /// audio sont coalescibles mais critiques (voir
    /// `is_critical`) : une valeur en attente peut être
    /// remplacée par la suivante, jamais perdue ni éjectée
    /// — et jamais fusionnée à travers un événement
    /// critique (barrière d'ordre, voir `EventQueue::push`).
    fn coalescible(&self) -> bool {
        matches!(
            self,
            PlayerEvent::Position(_)
                | PlayerEvent::Volume(_)
                | PlayerEvent::Speed(_) | PlayerEvent::Muted(_)
                | PlayerEvent::Buffered(_)
                | PlayerEvent::PlaylistPos(_)
                | PlayerEvent::Path(_)
                | PlayerEvent::AudioDeviceChanged(_)
                | PlayerEvent::AudioDeviceListChanged(_)
        )
    }
    /// Critique = jamais perdue : le thread libmpv réessaie
    /// jusqu'à place libre dans le canal, et la file ne
    /// l'éjecte pas (elle dépasse sa capacité plutôt).
    /// `PlaylistPos`/`Path` identifient l'élément courant :
    /// les perdre désynchroniserait playlist/historique, et
    /// ils sont rares (changement d'élément), donc critiques.
    /// Idem périphériques audio : rares (branchement,
    /// bascule), et les perdre laisserait un menu ouvert
    /// périmé jusqu'à sa réouverture.
    pub fn is_critical(&self) -> bool {
        matches!(
            self,
            PlayerEvent::PlaylistPos(_)
                | PlayerEvent::Path(_)
                | PlayerEvent::FileLoaded
                | PlayerEvent::EndFile(_)
                | PlayerEvent::EofReached(_)
                | PlayerEvent::Error(_)
                | PlayerEvent::AudioDeviceChanged(_)
                | PlayerEvent::AudioDeviceListChanged(_)
        )
    }
    fn same_kind(&self, other: &PlayerEvent) -> bool {
        std::mem::discriminant(self) == std::mem::discriminant(other)
    }
}

pub struct EventQueue {
    queue: VecDeque<PlayerEvent>,
    capacity: usize,
    pub dropped_coalescible: u64,
}

impl EventQueue {
    pub fn new(capacity: usize) -> Self {
        Self { queue: VecDeque::new(), capacity: capacity.max(8), dropped_coalescible: 0 }
    }
    pub fn push(&mut self, ev: PlayerEvent) {
        if ev.coalescible() {
            if let Some(pos) = self.queue.iter().rposition(|e| e.same_kind(&ev)) {
                // Barrière d'ordre : ne pas fusionner à travers
                // un événement critique. Ex. PlaylistPos(0),
                // FileLoaded, PlaylistPos(1) doivent arriver
                // dans cet ordre, pas PlaylistPos(1) avant le
                // FileLoaded de l'élément précédent.
                let barrier = self.queue.iter().skip(pos + 1).any(|e| e.is_critical());
                if !barrier {
                    self.queue[pos] = ev;
                    return;
                }
            }
        }
        if self.queue.len() >= self.capacity {
            // Éjecter le plus ancien coalescible non critique ;
            // une critique (y compris PlaylistPos/Path,
            // coalescibles) n'est jamais éjectée pour faire
            // de la place.
            if let Some(pos) = self
                .queue
                .iter()
                .position(|e| e.coalescible() && !e.is_critical())
            {
                self.queue.remove(pos);
                self.dropped_coalescible += 1;
            } else if ev.coalescible() && !ev.is_critical() {
                self.dropped_coalescible += 1;
                return;
            }
            // File pleine de critiques : on dépasse la capacité
            // plutôt que perdre une critique (cas pathologique).
        }
        self.queue.push_back(ev);
    }
    pub fn drain(&mut self) -> Vec<PlayerEvent> {
        self.queue.drain(..).collect()
    }
    pub fn len(&self) -> usize { self.queue.len() }
    pub fn is_empty(&self) -> bool { self.queue.is_empty() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coalescence_temps() {
        let mut q = EventQueue::new(256);
        for i in 0..100 {
            q.push(PlayerEvent::Position(i as f64));
        }
        assert_eq!(q.len(), 1);
        assert_eq!(q.drain(), vec![PlayerEvent::Position(99.0)]);
    }
    #[test]
    fn critiques_jamais_perdues() {
        let mut q = EventQueue::new(8);
        for i in 0..50 {
            q.push(PlayerEvent::Position(i as f64));
            q.push(PlayerEvent::Error(format!("e{i}")));
        }
        let out = q.drain();
        assert_eq!(out.iter().filter(|e| matches!(e, PlayerEvent::Error(_))).count(), 50);
    }
    #[test]
    fn playlist_pos_et_path_critiques() {
        assert!(PlayerEvent::PlaylistPos(0).is_critical());
        assert!(PlayerEvent::PlaylistPos(-1).is_critical());
        assert!(PlayerEvent::Path("a.mkv".into()).is_critical());
        assert!(PlayerEvent::EndFile(EndFileReason::Eof).is_critical());
        assert!(PlayerEvent::EndFile(EndFileReason::Stop).is_critical());
    }
    #[test]
    fn coalescence_playlist_pos_et_path_sans_barriere() {
        // Rafale sans événement critique entre les valeurs :
        // seule la dernière de chaque type survit.
        let mut q = EventQueue::new(256);
        q.push(PlayerEvent::PlaylistPos(0));
        q.push(PlayerEvent::PlaylistPos(1));
        q.push(PlayerEvent::PlaylistPos(2));
        assert_eq!(q.drain(), vec![PlayerEvent::PlaylistPos(2)]);
        q.push(PlayerEvent::Path("a.mkv".into()));
        q.push(PlayerEvent::Path("b.mkv".into()));
        assert_eq!(q.drain(), vec![PlayerEvent::Path("b.mkv".into())]);
    }
    #[test]
    fn pas_de_coalescence_a_travers_une_critique() {
        // L'ordre relatif aux critiques est préservé : pas de
        // fusion par-dessus FileLoaded / EndFile.
        let mut q = EventQueue::new(256);
        q.push(PlayerEvent::PlaylistPos(0));
        q.push(PlayerEvent::FileLoaded);
        q.push(PlayerEvent::PlaylistPos(1));
        assert_eq!(
            q.drain(),
            vec![
                PlayerEvent::PlaylistPos(0),
                PlayerEvent::FileLoaded,
                PlayerEvent::PlaylistPos(1),
            ]
        );
        q.push(PlayerEvent::Path("a.mkv".into()));
        q.push(PlayerEvent::EndFile(EndFileReason::Eof));
        q.push(PlayerEvent::Path("b.mkv".into()));
        assert_eq!(
            q.drain(),
            vec![
                PlayerEvent::Path("a.mkv".into()),
                PlayerEvent::EndFile(EndFileReason::Eof),
                PlayerEvent::Path("b.mkv".into()),
            ]
        );
    }
    #[test]
    fn playlist_pos_et_path_jamais_ejectes() {
        // File pleine de critiques : PlaylistPos/Path dépassent
        // la capacité au lieu d'être éjectés ou abandonnés,
        // alors qu'une Position coalescible est abandonnée.
        let mut q = EventQueue::new(8);
        for i in 0..8 {
            q.push(PlayerEvent::Error(format!("e{i}")));
        }
        q.push(PlayerEvent::PlaylistPos(3));
        q.push(PlayerEvent::Path("c.mkv".into()));
        q.push(PlayerEvent::Position(1.0));
        let out = q.drain();
        assert_eq!(out.len(), 10);
        assert!(out.contains(&PlayerEvent::PlaylistPos(3)));
        assert!(out.contains(&PlayerEvent::Path("c.mkv".into())));
        assert!(!out.iter().any(|e| matches!(e, PlayerEvent::Position(_))));
        assert_eq!(q.dropped_coalescible, 1);
    }
    #[test]
    fn end_file_raisons_distinctes_non_fusionnees() {
        let mut q = EventQueue::new(256);
        q.push(PlayerEvent::EndFile(EndFileReason::Stop));
        q.push(PlayerEvent::EndFile(EndFileReason::Eof));
        assert_eq!(
            q.drain(),
            vec![
                PlayerEvent::EndFile(EndFileReason::Stop),
                PlayerEvent::EndFile(EndFileReason::Eof),
            ]
        );
        assert_ne!(EndFileReason::Eof, EndFileReason::Stop);
    }
    #[test]
    fn peripheriques_audio_coalesces_critiques_jamais_ejectes() {
        // Rafale branchement/bascule : seule la dernière
        // valeur de chaque propriété compte, mais elle ne
        // doit jamais être perdue (menu ouvert à jour).
        let mut q = EventQueue::new(8);
        q.push(PlayerEvent::AudioDeviceChanged(Some("auto".into())));
        q.push(PlayerEvent::AudioDeviceChanged(Some("wasapi/{a}".into())));
        q.push(PlayerEvent::AudioDeviceListChanged(Some(vec![])));
        q.push(PlayerEvent::AudioDeviceListChanged(None));
        assert_eq!(
            q.drain(),
            vec![
                PlayerEvent::AudioDeviceChanged(Some("wasapi/{a}".into())),
                PlayerEvent::AudioDeviceListChanged(None),
            ]
        );
        // Entrelacés, la barrière d'ordre des critiques les
        // garde tous, dans l'ordre : le traitement en file
        // aboutit quand même à la dernière valeur de chaque
        // propriété.
        q.push(PlayerEvent::AudioDeviceChanged(Some("auto".into())));
        q.push(PlayerEvent::AudioDeviceListChanged(Some(vec![])));
        q.push(PlayerEvent::AudioDeviceChanged(Some("wasapi/{a}".into())));
        assert_eq!(q.drain().len(), 3);
        assert!(PlayerEvent::AudioDeviceChanged(None).is_critical());
        assert!(PlayerEvent::AudioDeviceListChanged(None).is_critical());
        // File pleine de critiques : les périphériques
        // dépassent la capacité au lieu d'être éjectés.
        for i in 0..8 {
            q.push(PlayerEvent::Error(format!("e{i}")));
        }
        q.push(PlayerEvent::AudioDeviceChanged(Some("auto".into())));
        let out = q.drain();
        assert_eq!(out.len(), 9);
        assert!(out.contains(&PlayerEvent::AudioDeviceChanged(Some("auto".into()))));
    }
}
