//! Événements libmpv -> interface : canal borné, coalescence
//! des valeurs fréquentes (temps/volume), critiques jamais
//! perdues. Aucun polling.

use std::collections::VecDeque;

#[derive(Clone, Debug, PartialEq)]
pub enum PlayerEvent {
    Position(f64),
    Duration(f64),
    Paused(bool),
    Volume(f64),
    Speed(f64),
    Title(String),
    FileLoaded,
    EndFile,
    Error(String),
    FrameDrops(i64),
}

impl PlayerEvent {
    fn coalescible(&self) -> bool {
        matches!(self, PlayerEvent::Position(_) | PlayerEvent::Volume(_) | PlayerEvent::Speed(_))
    }
    pub fn is_critical(&self) -> bool {
        matches!(self, PlayerEvent::FileLoaded | PlayerEvent::EndFile | PlayerEvent::Error(_))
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
            if let Some(slot) = self.queue.iter_mut().find(|e| e.same_kind(&ev)) {
                *slot = ev;
                return;
            }
        }
        if self.queue.len() >= self.capacity {
            // Éjecter le plus ancien coalescible ; une critique
            // n'est jamais éjectée pour faire de la place.
            if let Some(pos) = self.queue.iter().position(|e| e.coalescible()) {
                self.queue.remove(pos);
                self.dropped_coalescible += 1;
            } else if ev.coalescible() {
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
}
