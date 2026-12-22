//! Cursor placement and hook lifetime are local concerns. Neither owns the
//! listening socket, the authenticated sessions or preview permissions.
use super::*;
use crate::router::Recovery;
use std::{
    cell::Cell,
    thread,
    time::{Duration, Instant},
};

// The cursor can keep moving even after Windows has dropped our hook.
// Observe only whether it moved. Never synthesize input from these samples.
// Check once per gap, not on every event over a restricted application.
#[derive(Default)]
pub(super) struct MotionWatch {
    next: Option<Instant>,
    previous: Option<(i32, i32)>,
    missed: u8,
    checked_edge: bool,
}

impl MotionWatch {
    pub fn reset(&mut self) {
        *self = Self::default();
        CURRENT.with(|s| {
            if let Some(c) = s.borrow_mut().as_mut() {
                c.observed = false;
                c.interrupted = false;
                c.last_local = None;
                c.wheel = (0, 0);
            }
        });
    }

    fn needs_check(&mut self, point: (i32, i32), observed: bool) -> bool {
        let moved = self.previous.replace(point).is_some_and(|p| p != point);
        if observed {
            self.missed = 0;
        } else if moved && self.missed < 2 {
            self.missed += 1;
            return self.missed == 2;
        }
        false
    }

    pub fn interrupted(&mut self, hook: &mut Hook) -> Result<bool> {
        let now = Instant::now();
        let poll = self.next.is_none_or(|deadline| now >= deadline);
        let (fault, observed) = CURRENT.with(|s| {
            let mut slot = s.borrow_mut();
            let Some(c) = slot.as_mut() else {
                return (false, false);
            };
            (
                std::mem::take(&mut c.interrupted),
                poll && std::mem::take(&mut c.observed),
            )
        });
        if fault || !poll {
            return Ok(fault);
        }
        self.next = Some(now + Duration::from_millis(125));
        let mut point = POINT::default();
        // SAFETY: sample the current desktop, only into this local value.
        if unsafe { GetCursorPos(&mut point) } == 0 {
            self.previous = None;
            return Ok(false);
        }
        let previous = self.previous;
        if self.needs_check((point.x, point.y), observed)
            && input_desktop::receiving_input()
            && hook.renew()?
        {
            return Ok(true);
        }
        // Only a motion gap on a real, enabled seam warrants a privilege
        // check. This never requests elevation or routes sampled input.
        if observed {
            self.checked_edge = false;
        } else if !self.checked_edge
            && self.missed > 0
            && previous.is_some()
            && let Some((r, d)) = CURRENT.with(|s| s.borrow().as_ref().map(|c| (c.r.clone(), c.d)))
        {
            let (x, y) = (point.x - d.x, point.y - d.y);
            let seam =
                (x == 0 || x == d.w - 1 || y == 0 || y == d.h - 1) && r.lock().can_suggest(x, y);
            if seam {
                self.checked_edge = true;
                if input_desktop::receiving_input() && compatibility::elevated_foreground() {
                    r.lock().suggest_compatibility();
                }
            }
        }
        Ok(false)
    }
}

#[derive(Default)]
pub(super) struct Edge {
    rejected: bool,
}

impl Edge {
    // Do not turn a single rejected push into hundreds of new attempts.
    // Require actual local movement instead of retrying on a timer.
    pub fn blocked(&mut self, x: i32, y: i32, width: i32, height: i32) -> bool {
        const INSET: i32 = 6;
        if self.rejected
            && (INSET..width - INSET).contains(&x)
            && (INSET..height - INSET).contains(&y)
        {
            self.rejected = false;
        }
        self.rejected
    }
}

pub(super) fn placement(
    r: &Shared,
    keys: &keyboard::SharedKeys,
    entry: Option<u64>,
    placed: bool,
) -> bool {
    if placed {
        return entry.is_some_and(|ticket| r.lock().cursor_parked(ticket));
    }
    let mut router = r.lock();
    if let Some(ticket) = entry {
        if !router.reject_entry(ticket) {
            // Reclaim, a layout change or a newer gesture won the race.
            return false;
        }
    } else {
        // A failed return, unlike a rejected entry, follows a real handoff.
        router.capture_failed(Recovery::Pointer, keys.lock().held());
    }
    CURRENT.with(|slot| {
        if let Some(c) = slot.borrow_mut().as_mut() {
            c.edge.rejected = true;
            c.last_local = None;
            c.wheel = (0, 0);
        }
    });
    false
}

// Initial setup errors still go to the normal start dialog. Once ready,
// restart just the native pumps. Their RAII owners have already unhooked
// and joined the previous workers before a new attempt is allowed.
pub(super) fn supervise(
    r: &Shared,
    keys: &keyboard::SharedKeys,
    stop: &AtomicBool,
    ready: &dyn Fn(),
    mut run: impl FnMut(&dyn Fn()) -> Result<()>,
) -> Result<()> {
    let started = Cell::new(false);
    let online = || {
        r.lock().capture_ready();
        if !started.replace(true) {
            ready();
        }
    };
    let mut delay = Duration::from_millis(100);
    while !stop.load(Ordering::Acquire) {
        let since = Instant::now();
        let result = run(&online);
        if result.is_ok() || !started.get() || stop.load(Ordering::Acquire) {
            return result;
        }
        {
            let mut router = r.lock();
            if router.recovery() != Some(Recovery::Retrying) {
                router.capture_failed(Recovery::Retrying, keys.lock().held());
            }
        }
        if since.elapsed() >= Duration::from_secs(5) {
            delay = Duration::from_millis(100);
        }
        let until = Instant::now() + delay;
        while Instant::now() < until {
            if stop.load(Ordering::Acquire) {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(20));
        }
        delay = (delay * 2).min(Duration::from_secs(2));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::router::{Device, Follow, Outbox, Packet, Router};
    use parking_lot::Mutex;
    use std::sync::Arc;

    fn setup() -> (Shared, Arc<Outbox>, keyboard::SharedKeys) {
        let mut router = Router::new(Device {
            id: LOCAL.into(),
            os: OS.into(),
            w: 1920,
            h: 1080,
            ..Default::default()
        });
        let out = Arc::new(Outbox::default());
        router.connect(
            Device {
                id: "peer".into(),
                os: "macOS".into(),
                w: 1440,
                h: 900,
                side: "left".into(),
                ..Default::default()
            },
            out.clone(),
        );
        router.capture_ready();
        (
            Arc::new(Mutex::new(router)),
            out,
            keyboard::SharedKeys::default(),
        )
    }

    fn push(r: &Shared) -> Option<u64> {
        let mut router = r.lock();
        assert!(router.motion(0, 540, -24, 0));
        assert_eq!(router.focus.mouse, LOCAL);
        assert!(router.entry_pending());
        router.entry_ticket()
    }

    #[test]
    fn rejected_entry_never_advertises_a_crossing_or_closes_a_peer() {
        for policy in [Follow::Smart, Follow::Always, Follow::Click] {
            let (r, out, keys) = setup();
            r.lock().follow(policy);
            let ticket = push(&r);
            assert_eq!(out.pending_input(), 0);
            assert!(!placement(&r, &keys, ticket, false));
            assert_eq!(out.pending_input(), 0);
            {
                let mut router = r.lock();
                assert!(router.online("peer"));
                assert_eq!(router.recovery(), Some(Recovery::Pointer));
                assert_eq!(router.crossings, 0);
                assert_eq!(router.focus.keyboard, LOCAL);
                assert!(!router.input(Event::Key(30, true)));
                assert!(!router.input(Event::Key(30, false)));
                router.follow(Follow::Always);
                router.follow(policy);
            }
            assert!(placement(&r, &keys, push(&r), true));
            let mut router = r.lock();
            assert_eq!(router.crossings, 1);
            assert_eq!(router.recovery(), None);
            assert_eq!(router.focus.mouse, "peer");
            assert_eq!(
                router.focus.keyboard,
                if policy == Follow::Click {
                    LOCAL
                } else {
                    "peer"
                }
            );
            router.primary_click();
            assert_eq!(router.focus.keyboard, "peer");
            assert_eq!(out.pending_input(), 1);
        }
    }

    #[test]
    fn rejected_pointer_does_not_cancel_a_pinned_keyboard() {
        let (r, out, keys) = setup();
        {
            let mut router = r.lock();
            router.target("keyboard", "peer").unwrap();
            assert!(router.input(Event::Key(30, true)));
        }
        let ticket = push(&r);
        assert!(!placement(&r, &keys, ticket, false));
        assert!(!placement(&r, &keys, ticket, true));
        let mut router = r.lock();
        assert_eq!(router.focus.mouse, LOCAL);
        assert_eq!(router.focus.keyboard, "peer");
        assert!(router.focus.split);
        assert_eq!(router.crossings, 0);
        assert!(router.input(Event::Key(30, false)));
        assert_eq!(out.pending_input(), 2);
        assert_eq!(out.next(), Some(Event::Key(30, true)));
        assert_eq!(out.next(), Some(Event::Key(30, false)));
    }

    #[test]
    fn no_late_commit_after_reclaim_replacement_or_desktop_switch() {
        let (r, out, keys) = setup();
        let ticket = push(&r);
        assert!(r.lock().input(Event::Key(88, true)));
        assert!(r.lock().input(Event::Key(88, false)));
        let next = push(&r);
        assert!(!placement(&r, &keys, ticket, true));
        assert!(!placement(&r, &keys, ticket, false));
        assert_eq!(r.lock().recovery(), None);
        assert!(!placement(&r, &keys, None, true));
        assert_eq!(r.lock().entry_ticket(), next);
        let mut desktop = input_desktop::Access::default();
        desktop.observe(false, &r, &keys);
        assert!(r.lock().target("mouse", "peer").is_err());
        desktop.observe(true, &r, &keys);
        assert!(!placement(&r, &keys, next, true));
        for event in [Event::Button(1, true), Event::Key(30, true)] {
            let ticket = push(&r);
            assert!(!r.lock().input(event));
            assert!(!placement(&r, &keys, ticket, true));
            r.lock().input(if matches!(event, Event::Key(..)) {
                Event::Key(30, false)
            } else {
                Event::Button(1, false)
            });
        }
        let last = push(&r);
        r.lock().disconnected("peer", &out);
        assert!(!placement(&r, &keys, last, true));
        assert_eq!(r.lock().crossings, 0);
    }

    #[test]
    fn denied_return_flushes_remote_input_but_preserves_the_picture_queue() {
        let (r, out, keys) = setup();
        assert!(placement(&r, &keys, push(&r), true));
        out.pictures([vec![1, 2, 3, 4]].into(), false);
        {
            let mut router = r.lock();
            assert!(router.input(Event::Key(30, true)));
            assert!(router.input(Event::Button(1, true)));
            router.home();
            assert!(router.poll().2.is_some());
        }
        assert!(!placement(&r, &keys, None, false));
        assert!(r.lock().input(Event::Button(1, false)));
        assert!(r.lock().online("peer"));
        assert!(r.lock().poll().2.is_none());
        assert_eq!(out.pending_input(), 2);
        assert_eq!(out.next(), Some(Event::ReleaseKeys));
        assert_eq!(out.next(), Some(Event::ReleaseMouse));
        assert!(matches!(out.packet(),Some(Packet::Picture(data)) if data==[1,2,3,4]));
    }

    #[test]
    fn rejected_edge_requires_a_fresh_inward_motion() {
        let mut edge = Edge { rejected: true };
        for x in [0, 1, 0, 3, 0, 5] {
            assert!(edge.blocked(x, 400, 1920, 1080));
        }
        assert!(!edge.blocked(6, 400, 1920, 1080));
        assert!(!edge.blocked(0, 400, 1920, 1080));
    }

    #[test]
    fn silent_motion_is_only_a_one_shot_reason_to_check_the_hook() {
        let mut watch = MotionWatch::default();
        assert!(!watch.needs_check((0, 0), false));
        assert!(!watch.needs_check((4, 5), false));
        assert!(!watch.needs_check((4, 5), false));
        assert!(!watch.needs_check((5, 6), true));
        assert!(!watch.needs_check((7, 6), false));
        assert!(watch.needs_check((8, 6), false));
        for x in 9..100 {
            assert!(!watch.needs_check((x, 6), false));
        }
        watch.reset();
        assert!(!watch.needs_check((2, 2), false));
        assert!(!watch.needs_check((2, 3), false));
        assert!(watch.needs_check((2, 4), false));
    }

    #[test]
    fn lost_button_up_and_locked_restart_never_stick_or_grant_control() {
        for kind in [Recovery::Retrying, Recovery::MouseGap] {
            let (r, _, keys) = setup();
            let mut router = r.lock();
            assert!(!router.input(Event::Button(1, true)));
            router.capture_failed(kind, keys.lock().held());
            router.dismiss_recovery();
            if kind == Recovery::Retrying {
                assert_eq!(router.recovery(), Some(kind));
                assert!(router.target("mouse", "peer").is_err());
                router.capture_ready();
            }
            // No second click should be needed to clear the lost up.
            assert!(router.motion(0, 540, -24, 0));
            assert!(router.entry_pending());
            router.input_desktop_lost();
            router.capture_failed(Recovery::Retrying, keys.lock().held());
            router.capture_ready();
            assert!(!router.entry_pending());
            assert!(router.target("mouse", "peer").is_err());
            assert!(!router.motion(0, 540, -24, 0));
            router.desktop_resumed();
            assert!(router.motion(0, 540, -24, 0));
        }
    }

    #[test]
    fn restart_only_after_startup_and_do_not_repeat_the_ready_signal() {
        let (r, out, keys) = setup();
        let stop = AtomicBool::new(false);
        let started = Cell::new(0);
        let ready = || started.set(started.get() + 1);
        let fail = || anyhow::anyhow!("test pump failure");
        assert!(supervise(&r, &keys, &stop, &ready, |_| Err(fail())).is_err());
        assert_eq!(started.get(), 0);
        let mut attempt = 0;
        supervise(&r, &keys, &stop, &ready, |online| {
            attempt += 1;
            match attempt {
                1 => {
                    online();
                    assert!(placement(&r, &keys, push(&r), true));
                    Err(fail())
                }
                2 => {
                    let mut router = r.lock();
                    assert!(router.online("peer"));
                    assert_eq!(router.focus.mouse, LOCAL);
                    assert_eq!(router.focus.keyboard, LOCAL);
                    assert!(router.target("keyboard", "peer").is_err());
                    assert!(!router.motion(0, 540, -28, 0));
                    assert_eq!(out.pending_input(), 2);
                    Err(fail())
                }
                3 => {
                    online();
                    assert_eq!(r.lock().recovery(), None);
                    assert!(placement(&r, &keys, push(&r), true));
                    Ok(())
                }
                _ => panic!("unexpected attempt"),
            }
        })
        .unwrap();
        assert_eq!(started.get(), 1);
        assert_eq!(attempt, 3);
    }
}
