//! Input-specific lifetime, separate for every connection. A slow receiver
//! can end its own held keys, never change a route or renew another peer.
use super::{Buffer, Event, Outbox, Router};
use std::time::{Duration, Instant};

// A working Windows pump requests a 50ms tick. Allow several missed ticks
// before expiring a hold, independently of the much longer LAN idle timeout.
pub(crate) const KEY_LEASE: Duration = Duration::from_millis(350);
const MAX_QUEUED: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeySignal {
    Pulse,
    Expired,
    Ready,
}

#[derive(Default)]
pub(super) struct Delivery {
    pub(super) signal: Option<KeySignal>,
    pub(super) interrupted: bool,
    last_problem: Option<Instant>,
    stats: Totals,
    last_pulse: Option<Instant>,
}

// Process-local totals, exposed only through the opt-in session statistics.
// No key identifier, input history, device name or timestamp leaves here.
#[derive(Default, Copy, Clone, serde::Serialize)]
pub(crate) struct Totals {
    guard: bool,
    dequeued: u64,
    applied: u64,
    max_queue_us: u64,
    stale_batches: u64,
    lease_expired: u64,
    unconfirmed: u64,
    capture_interruptions: u64,
    late_callbacks: u64,
}

impl Delivery {
    pub(super) fn stop_pulses(&mut self) {
        self.last_pulse = None;
        if self.signal == Some(KeySignal::Pulse) {
            self.signal = None;
        }
    }
}

impl Buffer {
    pub(super) fn take_signal(&mut self, now: Instant) -> Option<KeySignal> {
        if self.keys.signal == Some(KeySignal::Pulse) {
            let at = self.keys.last_pulse?;
            if now.saturating_duration_since(at) >= MAX_QUEUED {
                self.keys.stop_pulses();
                return None;
            }
            // Like a single marker in the FIFO. Never overtake a pending
            // down, and never let later typing starve a held modifier.
            if self.events.front().is_some_and(|p| p.queued <= at) {
                return None;
            }
            self.keys.last_pulse = None;
        }
        self.keys.signal.take()
    }

    pub(super) fn abandon_keys(&mut self) {
        self.events
            .retain(|p| !matches!(p.event, Event::Key(..) | Event::ReleaseKeys));
        self.merge_motion = false;
        self.last_key = None;
        self.keys.stop_pulses();
        self.keys.interrupted = true;
    }

    pub(super) fn pop_fresh(&mut self, now: Instant) -> Option<Event> {
        let item = self.events.pop_front()?;
        if !matches!(item.event, Event::Key(..)) {
            return Some(item.event);
        }
        let wait = now.saturating_duration_since(item.queued);
        self.keys.stats.max_queue_us = self.keys.stats.max_queue_us.max(wait.as_micros() as u64);
        if wait >= MAX_QUEUED {
            // An up may already be in the queue. Never discard it without
            // also releasing anything that made it onto the wire earlier.
            self.abandon_keys();
            self.keys.stats.stale_batches += 1;
            self.keys.last_problem = Some(now);
            return Some(Event::ReleaseKeys);
        }
        self.keys.stats.dequeued += 1;
        Some(item.event)
    }
}

impl Outbox {
    pub(crate) fn enable_key_guard(&self) {
        self.buffer.lock().keys.stats.guard = true;
    }

    pub(crate) fn keyboard_stats(&self) -> Totals {
        self.buffer.lock().keys.stats
    }

    pub(crate) fn key_applied(&self) {
        self.buffer.lock().keys.stats.applied += 1;
    }

    #[cfg(test)]
    pub(super) fn stale_batches(&self) -> u64 {
        self.keyboard_stats().stale_batches
    }

    pub(crate) fn expire_keys(&self) {
        let mut b = self.buffer.lock();
        if !b.closed {
            b.keys.signal = Some(KeySignal::Expired);
            b.keys.stats.lease_expired += 1;
            self.ready.notify_one();
        }
    }

    // The writer is the only socket producer. A Ready marker is therefore
    // ordered *after* the last in-flight packet, but before any fresh stroke.
    pub(crate) fn reset_keys(&self) {
        let mut b = self.buffer.lock();
        if !b.closed {
            b.abandon_keys();
            b.keys.signal = Some(KeySignal::Ready);
            b.keys.stats.lease_expired += 1;
            b.keys.last_problem = Some(Instant::now());
            self.ready.notify_one();
        }
    }

    #[cfg(any(windows, test))]
    pub(super) fn pulse(&self) {
        let mut b = self.buffer.lock();
        if b.keys.stats.guard
            && !b.closed
            && !b.input_paused
            && !b.keys.interrupted
            && b.keys.signal.is_none()
        {
            b.keys.signal = Some(KeySignal::Pulse);
            b.keys.last_pulse = Some(Instant::now());
            self.notify_input();
        }
    }
}

impl Router {
    #[cfg(windows)]
    pub(crate) fn holding_remote_key(&self) -> bool {
        self.keyboard.remote_held()
    }

    #[cfg(windows)]
    pub(crate) fn capture_delayed(&mut self, held: impl Iterator<Item = (u16, bool)>) {
        if let Some((_, out)) = self.peers.get(&self.focus.keyboard) {
            let mut b = out.buffer.lock();
            if !b.closed {
                b.abandon_keys();
                b.keys.last_problem = Some(Instant::now());
                b.keys.stats.late_callbacks += 1;
                b.events.push_front(Event::ReleaseKeys.into());
                out.ready.notify_one();
            }
        }
        self.keyboard.recover(held);
    }

    pub(crate) fn recently_released_keys(&self) -> bool {
        self.peers
            .get(&self.focus.keyboard)
            .is_some_and(|(_, out)| {
                out.buffer
                    .lock()
                    .keys
                    .last_problem
                    .is_some_and(|at| at.elapsed() < Duration::from_secs(6))
            })
    }

    pub(crate) fn dismiss_key_notice(&self) {
        if let Some((_, out)) = self.peers.get(&self.focus.keyboard) {
            out.buffer.lock().keys.last_problem = None;
        }
    }

    #[cfg(windows)]
    pub(super) fn note_capture_fault(&self) {
        if let Some((_, out)) = self.peers.get(&self.focus.keyboard) {
            out.buffer.lock().keys.stats.capture_interruptions += 1;
        }
    }

    #[cfg(windows)]
    pub(crate) fn expire_unconfirmed_key(&mut self, code: u16) -> bool {
        let Some(id) = self.keyboard.abandon(code) else {
            return false;
        };
        if let Some((_, out)) = self.peers.get(&id) {
            out.key(Event::Key(code, false), self.keyboard.remote_held());
            let mut b = out.buffer.lock();
            b.keys.last_problem = Some(Instant::now());
            b.keys.stats.unconfirmed += 1;
        }
        true
    }

    pub(super) fn sync_keyboard(&mut self) {
        if let Some((_, out)) = self.peers.get(&self.focus.keyboard)
            && std::mem::take(&mut out.buffer.lock().keys.interrupted)
        {
            // No Home here. A lapse belongs to this keyboard alone. A
            // physical repeat cannot become a fresh press on a second desk.
            self.keyboard.cancel_remote();
        }
    }

    #[cfg(any(windows, test))]
    pub(crate) fn keyboard_tick(&mut self) {
        self.sync_keyboard();
        if self.keyboard.remote_held()
            && let Some((_, out)) = self.peers.get(&self.focus.keyboard)
        {
            out.pulse();
        }
    }
}
