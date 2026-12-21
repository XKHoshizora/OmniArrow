//! Local, short-lived hints for the canvas. No per-event log, payload,
//! network probes or protocol changes. The input callback never touches this.

use crate::router::Event;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Instant;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LinkEffect {
    #[default]
    Breathe,
    Static,
    Traffic,
}

/// Input travels from host to receiver. Pictures may travel in either
/// direction. Sent/received are always relative to the local computer.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Traffic {
    pub input: bool,
    pub sent: bool,
    pub received: bool,
}

// A single event must survive the console's 550 ms polling interval. Coalesce
// bursts and expose only the presence of recent activity to either frontend.
const INPUT_MS: u64 = 750;
// Live thumbnails arrive at most once per second. Leave enough margin
// between frames to avoid a false idle flash on every preview tick.
const FRAME_MS: u64 = 1350;

#[derive(Default)]
pub struct Activity {
    enabled: AtomicBool,
    input: AtomicU64,
    sent: AtomicU64,
    received: AtomicU64,
}

fn now() -> u64 {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}

impl Activity {
    pub fn enable(&self, enabled: bool) {
        self.enabled.store(false, Ordering::Relaxed);
        for stamp in [&self.input, &self.sent, &self.received] {
            stamp.store(0, Ordering::Relaxed);
        }
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    fn mark(&self, stamp: &AtomicU64) {
        if self.enabled.load(Ordering::Relaxed) {
            stamp.store(now(), Ordering::Relaxed);
        }
    }

    pub fn input(&self, event: Event) {
        if matches!(
            event,
            Event::Move(..) | Event::Button(..) | Event::Key(..) | Event::Wheel(..)
        ) {
            self.mark(&self.input);
        }
    }

    pub fn sent_frame(&self) {
        self.mark(&self.sent);
    }

    pub fn received_frame(&self) {
        self.mark(&self.received);
    }

    pub fn sample(&self) -> Option<Traffic> {
        self.sample_at(now())
    }

    fn sample_at(&self, time: u64) -> Option<Traffic> {
        if !self.enabled.load(Ordering::Relaxed) {
            return None;
        }
        let recent = |stamp: &AtomicU64, window| {
            let seen = stamp.load(Ordering::Relaxed);
            seen != 0 && time.saturating_sub(seen) < window
        };
        let traffic = Traffic {
            input: recent(&self.input, INPUT_MS),
            sent: recent(&self.sent, FRAME_MS),
            received: recent(&self.received, FRAME_MS),
        };
        (traffic != Traffic::default()).then_some(traffic)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_replay_no_maintenance_and_no_input_contents() {
        let a = Activity::default();
        a.input(Event::Move(1, 2));
        a.received_frame();
        a.enable(true);
        for event in [Event::Ping, Event::ReleaseKeys, Event::ReleaseMouse] {
            a.input(event);
        }
        assert_eq!(a.sample(), None);
        a.input(Event::Key(17, true));
        a.sent_frame();
        let active = a.sample().unwrap();
        assert_eq!(
            serde_json::to_value(active).unwrap(),
            serde_json::json!({
                "input": true, "sent": true, "received": false
            })
        );
        a.received_frame();
        assert!(a.sample().unwrap().received);
        let gap = a.sample_at(now() + 1050).unwrap();
        assert!(gap.sent && gap.received && !gap.input);
        assert_eq!(a.sample_at(now() + FRAME_MS), None);
        a.enable(false);
        a.enable(true);
        assert_eq!(a.sample(), None);
    }
}
