//! Opt-in local diagnostics. Measure only consecutive visible canvas updates.
//! Never collect a screenshot, text, device identifier or an input event.
use super::*;
use std::time::SystemTime;

// The stats consumer can block or exit. Never back-pressure the UI thread or
// accumulate an unbounded history when stdout stops draining.
const LIMIT: usize = 512;

#[derive(Default)]
pub(super) struct Cadence {
    previous: Option<(u64, Instant)>,
    effect: Option<LinkEffect>,
    motion: bool,
    two_way: usize,
    intervals: Vec<u32>,
    dropped: u32,
    changed: bool,
}

impl Cadence {
    fn observe(&mut self, frame: u64, now: Instant, effect: Option<LinkEffect>, motion: bool) {
        if self.effect != effect || self.motion != motion {
            self.effect = effect;
            self.motion = motion;
            self.previous = None;
            self.changed = true;
        }
        if effect.is_none() {
            return;
        }
        if let Some((last, start)) = self.previous {
            if frame == last {
                return; // Multiple egui layout passes for the same frame.
            }
            if self.intervals.len() < LIMIT {
                let us = now.duration_since(start).as_micros();
                self.intervals.push(us.min(u32::MAX as u128) as u32);
            } else {
                self.dropped = self.dropped.saturating_add(1);
            }
        }
        self.previous = Some((frame, now));
    }

    pub(super) fn take(&mut self) -> Value {
        json!({
            "effect": self.effect,
            "motion": self.motion,
            "bidirectional": self.two_way,
            "frame_us": std::mem::take(&mut self.intervals),
            "dropped": std::mem::take(&mut self.dropped),
            "changed": std::mem::take(&mut self.changed)
        })
    }
}

impl Inner {
    pub(super) fn link_effect(&self) -> LinkEffect {
        self.comparison.unwrap_or(self.cfg.link_effect)
    }
    pub(super) fn refresh_activity(&self) {
        if let Some(run) = &self.run {
            for out in run.connections.values().filter_map(Weak::upgrade) {
                out.activity
                    .enable(self.link_effect() == LinkEffect::Traffic);
            }
        }
    }
    fn compare(&mut self, effect: Option<LinkEffect>) {
        let previous = self.link_effect();
        self.comparison = effect;
        if self.link_effect() != previous {
            self.refresh_activity();
        }
    }
}

// Local wall-clock slots let multiple machines sample the same effect without
// a control channel. The override never changes the saved user preference.
fn slot(seconds: u64) -> LinkEffect {
    match (seconds / 30) % 3 {
        0 => LinkEffect::Static,
        1 => LinkEffect::Breathe,
        _ => LinkEffect::Traffic,
    }
}

impl App {
    pub fn record_frame(
        &self,
        frame: u64,
        effect: Option<LinkEffect>,
        motion: bool,
        two_way: usize,
    ) {
        let mut c = self.cadence.lock();
        c.observe(frame, Instant::now(), effect, motion);
        c.two_way = two_way;
    }
    pub fn compare_links(&self, start: bool) {
        let mut i = self.inner.lock();
        if start || i.comparison.is_some() {
            let t = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
            i.compare(t.ok().map(|t| slot(t.as_secs())));
        }
    }
    pub fn end_comparison(&self) {
        self.inner.lock().compare(None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacing_ignores_repeated_passes_and_time_away_from_the_canvas() {
        let mut c = Cadence::default();
        let t = Instant::now();
        let mode = Some(LinkEffect::Breathe);
        let at = |ms| t + Duration::from_millis(ms);
        c.observe(3, t, mode, true);
        c.observe(3, at(2), mode, true);
        c.observe(4, at(16), mode, true);
        assert_eq!(c.take()["frame_us"], json!([16000]));
        c.observe(5, at(33), mode, true);
        let report = c.take();
        assert_eq!(report["frame_us"], json!([17000]));
        assert_eq!(report["changed"], false);
        c.observe(6, at(67), None, true);
        c.observe(7, at(3000), mode, true);
        c.observe(8, at(3500), Some(LinkEffect::Static), true);
        let report = c.take();
        assert_eq!(report["frame_us"], json!([]));
        assert_eq!(report["changed"], true);
        for n in 0..600 {
            c.observe(9 + n, at(4000 + n), mode, true);
        }
        let report = c.take();
        assert_eq!(report["frame_us"].as_array().unwrap().len(), LIMIT);
        assert_eq!(report["dropped"], 599 - LIMIT);
    }

    #[test]
    fn comparison_is_display_only_and_yields_to_manual_choice() {
        use LinkEffect::*;
        assert_eq!(
            [0, 29, 30, 60, 90].map(slot),
            [Static, Static, Breathe, Traffic, Static]
        );
        let dir = tempfile::tempdir().unwrap();
        let app = crate::app::tests::window_fixture(dir.path());
        let before = std::fs::read(&app.path).unwrap();
        app.inner.lock().compare(Some(Traffic));
        assert_eq!(app.snapshot().link_effect, Traffic);
        assert!(!app.snapshot().ready);
        assert_eq!(std::fs::read(&app.path).unwrap(), before);
        app.end_comparison();
        assert_eq!(app.snapshot().link_effect, Breathe);
        app.compare_links(true);
        app.command(Command {
            action: "linkEffect".into(),
            link_effect: Some(Static),
            ..Default::default()
        })
        .unwrap();
        app.compare_links(false);
        assert_eq!(app.snapshot().link_effect, Static);
        assert_eq!(app.inner.lock().comparison, None);
    }
}
