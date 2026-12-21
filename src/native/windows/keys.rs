//! The low-level hook sees key-down before Windows updates async key state.
//! Remember only in-flight strokes. Verify local holds at a later mouse
//! handoff, never inside the keyboard hook or for suppressed remote events.
use super::*;
use crate::router::Router;
use std::time::{Duration, Instant};

struct Stroke {
    code: u16,
    vk: u32,
    local: bool,
    since: Instant,
    last_repeat: Option<Instant>,
    may_repeat: bool,
}

// Ordinary typematic keys generate independent evidence at the source.
// Modifier keys, lock keys and overlapping holds cannot be inferred from a
// quiet keyboard. Only the most recent typematic key has a repeat clock.
fn repeats(code: u16) -> bool {
    matches!(code,2..=14 | 16..=28 | 30..=41 | 43..=53 | 55 | 57 | 71..=83 | 86 | 96 | 98 | 102..=111)
}

pub(super) struct RepeatTiming {
    pub first: Duration,
    pub next: Duration,
}

impl RepeatTiming {
    pub fn system() -> Option<Self> {
        use windows_sys::Win32::UI::Accessibility::FILTERKEYS;
        let mut filter = FILTERKEYS {
            cbSize: size_of::<FILTERKEYS>() as u32,
            ..Default::default()
        };
        let (mut delay, mut speed) = (0u32, 0u32);
        // SAFETY: each SPI_GET call writes only to the matching sized
        // structure or integer. Never change the user's repeat settings.
        unsafe {
            if SystemParametersInfoW(
                SPI_GETFILTERKEYS,
                filter.cbSize,
                (&raw mut filter).cast(),
                0,
            ) == 0
                || filter.dwFlags & FKF_FILTERKEYSON != 0
                || SystemParametersInfoW(SPI_GETKEYBOARDDELAY, 0, (&raw mut delay).cast(), 0) == 0
                || SystemParametersInfoW(SPI_GETKEYBOARDSPEED, 0, (&raw mut speed).cast(), 0) == 0
            {
                return None;
            }
        }
        Some(Self::from_settings(delay, speed))
    }

    fn from_settings(delay: u32, speed: u32) -> Self {
        // Windows settings are approximate. Allow scheduler jitter and
        // several missed repeats, including the slowest desktop setting.
        let first = 250 * (u64::from(delay.min(3)) + 1);
        let gap = 2000 * 31 / (31 * 5 + u64::from(speed.min(31)) * 55);
        Self {
            first: Duration::from_millis(first + 125),
            next: Duration::from_millis((gap * 2).max(180)),
        }
    }
}

#[derive(Default)]
pub(super) struct Keys(Vec<Stroke>);

impl Keys {
    pub(super) fn input(&mut self, router: &mut Router, data: &KBDLLHOOKSTRUCT) -> bool {
        self.transition(Some(router), data)
    }

    // If the router is unavailable, use the *stroke*, never an old focus
    // label, to decide whether Windows needs the matching release. New
    // downs are quarantined until up and never queued for later delivery.
    pub(super) fn interrupted(&mut self, data: &KBDLLHOOKSTRUCT) -> bool {
        self.transition(None, data)
    }

    pub(super) fn held(&self) -> impl Iterator<Item = (u16, bool)> + '_ {
        self.0.iter().map(|s| (s.code, s.local))
    }

    fn transition(&mut self, router: Option<&mut Router>, data: &KBDLLHOOKSTRUCT) -> bool {
        if data.flags & LLKHF_INJECTED != 0 {
            return false;
        }
        let vk = data.vkCode;
        let down = data.flags & LLKHF_UP == 0;
        let mut key = physical_key(data);
        // Some drivers omit or change the scan on release. Prefer a known
        // scan. Only fall back to the VK when it identifies exactly one hold
        // (Return and keypad Enter can share the same VK).
        if !down && !self.0.iter().any(|s| Some(s.code) == key) && trackable(vk) {
            let mut matches = self.0.iter().filter(|s| s.vk == vk);
            if let Some(held) = matches.next()
                && matches.next().is_none()
            {
                key = Some(held.code);
            }
        }
        let Some(code) = key else {
            return router.map_or(down, |r| r.focus.keyboard != LOCAL);
        };
        let blocked = match router {
            Some(r) => r.input(Event::Key(code, down)),
            None => self
                .0
                .iter()
                .find(|s| s.code == code)
                .map_or(down, |s| !s.local),
        };
        if !down {
            self.0.retain(|s| s.code != code);
        } else if let Some(current) = self.0.iter_mut().find(|s| s.code == code) {
            current.last_repeat = Some(Instant::now());
            current.may_repeat = repeats(code);
        } else {
            let may_repeat = repeats(code);
            if may_repeat {
                for previous in &mut self.0 {
                    previous.may_repeat = false;
                }
            }
            self.0.push(Stroke {
                code,
                vk,
                local: !blocked,
                since: Instant::now(),
                last_repeat: None,
                may_repeat,
            });
        }
        blocked
    }

    // This runs on the source keyboard thread, outside the hook. Missing
    // evidence only permits an up for a key that this session already owns.
    pub(super) fn expire(
        &mut self,
        router: &mut Router,
        now: Instant,
        timing: &RepeatTiming,
    ) -> bool {
        let mut interrupted = false;
        for key in &mut self.0 {
            if key.local || !key.may_repeat {
                continue;
            }
            let (at, limit) = key
                .last_repeat
                .map_or((key.since, timing.first), |at| (at, timing.next));
            if now.saturating_duration_since(at) >= limit {
                key.may_repeat = false;
                interrupted |= router.expire_unconfirmed_key(key.code);
            }
        }
        interrupted
    }

    pub(super) fn before_handoff(&mut self, router: &mut Router) {
        if self.0.is_empty() {
            return;
        }
        // SAFETY: only called from a physical mouse callback on the input
        // desktop, for VKs this hook already passed through to Windows.
        self.reconcile(router, Instant::now(), |vk| unsafe {
            GetAsyncKeyState(vk as i32) < 0
        });
    }

    fn reconcile(&mut self, router: &mut Router, now: Instant, held: impl Fn(u32) -> bool) {
        self.0.retain(|s| {
            if !s.local
                || now.duration_since(s.since) < Duration::from_millis(50)
                || (trackable(s.vk) && held(s.vk))
            {
                return true;
            }
            router.clear_released_local_key(s.code);
            false
        });
    }
}

fn trackable(vk: u32) -> bool {
    (1..=254).contains(&vk) && vk != u32::from(VK_PACKET) && vk != u32::from(VK_PROCESSKEY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::router::{Device, Follow, Outbox};
    use std::sync::Arc;

    fn desk(mode: Follow) -> (Router, Arc<Outbox>, Arc<Outbox>) {
        let mut router = Router::new(Device {
            w: 3440,
            h: 1440,
            ..Default::default()
        });
        router.follow(mode);
        let mut connect = |name: &str, side: &str, w, h| {
            let out = Arc::new(Outbox::default());
            router.connect(
                Device {
                    id: name.into(),
                    os: name.into(),
                    side: side.into(),
                    w,
                    h,
                    ..Default::default()
                },
                out.clone(),
            );
            out
        };
        let other = connect("macOS", "left", 1440, 900);
        let below = connect("Linux", "down", 1920, 1280);
        (router, other, below)
    }

    fn sample(vk: u16, scan: u32, flags: u32) -> KBDLLHOOKSTRUCT {
        KBDLLHOOKSTRUCT {
            vkCode: vk.into(),
            scanCode: scan,
            flags,
            ..Default::default()
        }
    }

    fn click(router: &mut Router) {
        for down in [true, false] {
            assert!(router.input(Event::Button(1, down)));
        }
    }

    #[test]
    fn absent_release_stops_a_repeat_without_stealing_the_next_keyboard() {
        for mode in [Follow::Smart, Follow::Click, Follow::Always] {
            let (mut router, other, linux) = desk(mode);
            router.target("keyboard", "Linux").unwrap();
            let mut keys = Keys::default();
            let timing = RepeatTiming::from_settings(1, 31);
            let press = sample(VK_A, 30, 0);
            assert!(keys.input(&mut router, &press));
            assert_eq!(linux.next(), Some(Event::Key(30, true)));
            let then = keys.0[0].since;
            assert!(!keys.expire(&mut router, then + Duration::from_millis(510), &timing));
            assert!(keys.expire(&mut router, then + Duration::from_millis(640), &timing));
            assert_eq!(linux.next(), Some(Event::Key(30, false)));
            assert_eq!(router.focus.keyboard, "Linux");
            router.target("keyboard", "macOS").unwrap();
            assert!(keys.input(&mut router, &press));
            for flags in [0, LLKHF_UP] {
                assert!(keys.input(&mut router, &sample(VK_B, 48, flags)));
            }
            assert!(keys.input(&mut router, &sample(VK_A, 30, LLKHF_UP)));
            assert_eq!(other.next(), Some(Event::Key(48, true)));
            assert_eq!(other.next(), Some(Event::Key(48, false)));
            assert_eq!(other.pending_input(), 0);
            assert!(keys.0.is_empty());
        }
    }

    #[test]
    fn genuine_repeat_refreshes_while_modifiers_and_overlapping_holds_are_not_timed_out() {
        let mut keys = Keys::default();
        let (mut router, _, linux) = desk(Follow::Smart);
        router.target("keyboard", "Linux").unwrap();
        let slow = RepeatTiming::from_settings(3, 0);
        let quick = RepeatTiming::from_settings(1, 31);
        let press = sample(VK_A, 30, 0);
        assert!(keys.input(&mut router, &press));
        assert!(!keys.expire(
            &mut router,
            keys.0[0].since + Duration::from_millis(1050),
            &slow
        ));
        for _ in 0..75 {
            assert!(keys.input(&mut router, &press));
            let at = keys.0[0].last_repeat.unwrap();
            assert!(!keys.expire(&mut router, at + Duration::from_millis(120), &quick));
            assert!(!keys.expire(&mut router, at + Duration::from_millis(440), &slow));
            router.keyboard_tick();
        }
        assert_eq!(linux.next(), Some(Event::Key(30, true)));
        assert_eq!(linux.pending_input(), 0);
        for (vk, scan) in [(VK_LCONTROL, 29), (VK_B, 48)] {
            assert!(keys.input(&mut router, &sample(vk, scan, 0)));
        }
        assert!(keys.input(&mut router, &sample(VK_B, 48, LLKHF_UP)));
        assert!(!keys.expire(
            &mut router,
            Instant::now() + Duration::from_secs(40),
            &quick
        ));
        for (vk, scan) in [(VK_A, 30), (VK_LCONTROL, 29)] {
            assert!(keys.input(&mut router, &sample(vk, scan, LLKHF_UP)));
        }
        assert!(keys.0.is_empty());
        assert_eq!(linux.pending_input(), 5);
    }

    #[test]
    fn missed_local_release_does_not_pin_keyboard_on_three_computers() {
        for mode in [Follow::Smart, Follow::Click, Follow::Always] {
            let (mut router, other, below) = desk(mode);
            let mut keys = Keys::default();
            assert!(!keys.input(&mut router, &sample(VK_A, 30, 0)));
            let now = Instant::now() + Duration::from_secs(1);
            keys.reconcile(&mut router, now, |_| false);
            assert!(router.motion(1720, 1439, 0, 10));
            assert_eq!(router.focus.mouse, "Linux");
            click(&mut router);
            assert_eq!(router.focus.keyboard, "Linux");
            assert!(matches!(below.next(), Some(Event::Move(_, 6))));
            for down in [true, false] {
                assert_eq!(below.next(), Some(Event::Button(1, down)));
            }
            for flags in [0, LLKHF_UP] {
                assert!(keys.input(&mut router, &sample(VK_A, 30, flags)));
                assert_eq!(below.next(), Some(Event::Key(30, flags == 0)));
            }
            assert!(keys.0.is_empty() && below.pending_input() == 0 && other.pending_input() == 0);
        }
    }

    #[test]
    fn return_click_resolves_a_missing_remote_up_without_polling_suppressed_keys() {
        for mode in [Follow::Smart, Follow::Click, Follow::Always] {
            let (mut r, other, below) = desk(mode);
            let mut keys = Keys::default();
            assert!(r.motion(1720, 1439, 0, 6));
            click(&mut r);
            let down = sample(VK_A, 30, 0);
            assert!(keys.input(&mut r, &down));
            assert!(r.motion(0, 0, 0, -20));
            assert!(r.poll().2.is_some());
            keys.reconcile(&mut r, Instant::now() + Duration::from_secs(1), |_| {
                panic!("a suppressed press has no reliable Windows key state")
            });
            for d in [true, false] {
                assert!(!r.input(Event::Button(1, d)));
            }
            assert_eq!(r.focus.keyboard, LOCAL);
            assert!(keys.input(&mut r, &down));
            for flags in [0, LLKHF_UP] {
                assert!(!keys.input(&mut r, &sample(VK_B, 48, flags)));
            }
            assert!(keys.input(&mut r, &sample(VK_A, 30, LLKHF_UP)));
            assert!(keys.0.is_empty());
            assert!(matches!(below.next(), Some(Event::Move(..))));
            for event in [
                Event::Button(1, true),
                Event::Button(1, false),
                Event::Key(30, true),
                Event::ReleaseMouse,
                Event::ReleaseKeys,
            ] {
                assert_eq!(below.next(), Some(event));
            }
            assert_eq!(below.pending_input() + other.pending_input(), 0);
        }
    }

    #[test]
    fn live_chords_remote_repeats_and_pinning_are_not_retargeted() {
        let (mut router, _, below) = desk(Follow::Smart);
        let mut keys = Keys::default();
        assert!(!keys.input(&mut router, &sample(VK_A, 30, 0)));
        assert!(router.motion(1720, 1439, 0, 2));
        let now = keys.0[0].since;
        keys.reconcile(&mut router, now, |_| panic!("too early"));
        keys.reconcile(&mut router, now + Duration::from_secs(1), |_| true);
        click(&mut router);
        assert_eq!(router.focus.keyboard, LOCAL);
        keys.reconcile(&mut router, now + Duration::from_secs(2), |_| false);
        click(&mut router);
        assert_eq!(router.focus.keyboard, "Linux");
        for _ in 0..5 {
            below.next().unwrap();
        }
        assert!(keys.input(&mut router, &sample(VK_A, 30, 0)));
        keys.reconcile(&mut router, now + Duration::from_secs(3), |_| {
            panic!("remote key polled")
        });
        assert!(keys.input(&mut router, &sample(VK_A, 30, LLKHF_UP)));
        assert_eq!(below.next(), Some(Event::Key(30, true)));
        assert_eq!(below.next(), Some(Event::Key(30, false)));
        router.target("keyboard", LOCAL).unwrap();
        assert!(!keys.input(&mut router, &sample(VK_A, 30, 0)));
        keys.reconcile(&mut router, now + Duration::from_secs(4), |_| false);
        click(&mut router);
        assert!(router.focus.split && router.focus.keyboard == LOCAL);
    }

    #[test]
    fn changed_release_scan_uses_the_held_code_and_ignores_injected_events() {
        let (mut router, _, below) = desk(Follow::Always);
        let mut keys = Keys::default();
        assert!(router.motion(1720, 1439, 0, 2));
        assert!(matches!(below.next(), Some(Event::Move(..))));
        assert!(keys.input(&mut router, &sample(VK_RETURN, 28, LLKHF_EXTENDED)));
        assert!(!keys.input(
            &mut router,
            &sample(VK_RETURN, 28, LLKHF_INJECTED | LLKHF_UP)
        ));
        assert_eq!(keys.0.len(), 1);
        assert!(keys.input(&mut router, &sample(VK_RETURN, 28, LLKHF_UP)));
        assert_eq!(below.next(), Some(Event::Key(96, true)));
        assert_eq!(below.next(), Some(Event::Key(96, false)));
        assert!(keys.0.is_empty() && below.pending_input() == 0);
    }

    #[test]
    fn physical_modifier_blocks_crossing_and_two_enter_keys_stay_distinct() {
        let (mut router, _, _) = desk(Follow::Always);
        let mut keys = Keys::default();
        assert!(!keys.input(&mut router, &sample(VK_LCONTROL, 29, 0)));
        keys.reconcile(&mut router, Instant::now() + Duration::from_secs(1), |_| {
            true
        });
        assert!(!router.motion(1720, 1439, 0, 1));
        assert!(!keys.input(&mut router, &sample(VK_LCONTROL, 29, LLKHF_UP)));
        for flags in [0, LLKHF_EXTENDED, LLKHF_UP] {
            assert!(!keys.input(&mut router, &sample(VK_RETURN, 28, flags)));
        }
        assert_eq!(keys.0.len(), 1);
        assert_eq!(keys.0[0].code, 96);
        assert!(!keys.input(
            &mut router,
            &sample(VK_RETURN, 28, LLKHF_UP | LLKHF_EXTENDED)
        ));
        assert!(keys.0.is_empty());
        assert!(router.motion(1720, 1439, 0, 1));
    }
}
