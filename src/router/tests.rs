#[test]
fn layout_uses_one_slot_yields_to_input_and_excludes_other_peers() {
    let mut r = desk();
    let out = Arc::new(Outbox::new(true));
    r.connect(device("laptop", "left", 1440, 900), out.clone());
    let legacy = connect(&mut r, "right");
    r.target("keyboard", "right").unwrap();
    r.target("mouse", "laptop").unwrap();
    assert!(matches!(out.packet(), Some(Packet::Input(Event::Move(..)))));
    let Some(Packet::Board(state)) = out.packet() else {
        panic!("missing board")
    };
    assert_eq!(state.offset, Position { x: -1000, y: 0 });
    assert_eq!(state.keyboard, Owner::Other);
    assert_eq!(state.mouse, Owner::Here);
    assert!(state.split);
    assert!(!serde_json::to_string(&state).unwrap().contains("right"));
    assert!(out.buffer.lock().board.is_none());
    assert!(legacy.buffer.lock().board.is_none());
    for (x, y) in [(0, 0), (999, -999), (i32::MIN, 0), (0, i32::MAX)] {
        assert!(!Position { x, y }.valid_offset());
    }
    assert!(
        Position {
            x: -2_000_000,
            y: 0
        }
        .valid_offset()
    );
}

use super::*;

#[test]
fn reconnect_starts_one_short_interval_without_refreshing_other_peers() {
    let mut r = desk();
    let other = connect(&mut r, "left");
    let first = other.buffer.lock().last_activity.unwrap();
    for _ in 0..2 {
        let peer = connect(&mut r, "down");
        {
            let b = peer.buffer.lock();
            let at = b.last_activity.unwrap();
            assert!(b.last_key.is_none());
            assert_eq!(b.idle_wait(at), ACTIVE_PING_INTERVAL);
            assert_eq!(b.idle_wait(at + ACTIVE_AFTER_INPUT), IDLE_PING_INTERVAL);
        }
        r.disconnect("down");
        assert!(peer.packet().is_none());
        assert_eq!(other.buffer.lock().last_activity, Some(first));
    }
}

#[test]
fn only_input_restarts_the_sending_peers_heartbeat() {
    let other = Outbox::default();
    for input in [
        Event::Move(4, 9),
        Event::Button(1, false),
        Event::Key(30, true),
        Event::Wheel(0, 1),
    ] {
        let out = Outbox::default();
        assert!(out.push(input));
        assert!(out.buffer.lock().last_activity.is_none());
        assert_eq!(out.next(), Some(input));
        let at = out.buffer.lock().last_activity.unwrap();
        assert_eq!(out.buffer.lock().idle_wait(at), ACTIVE_PING_INTERVAL);
        assert_eq!(other.buffer.lock().idle_wait(at), IDLE_PING_INTERVAL);

        for control in [Event::ReleaseMouse, Event::ReleaseKeys, Event::Ping] {
            assert!(out.push(control));
            assert_eq!(out.next(), Some(control));
        }
        out.pictures(VecDeque::from([vec![1]]), false);
        assert!(matches!(out.packet(), Some(Packet::Picture(_))));
        let b = out.buffer.lock();
        assert_eq!(b.last_activity, Some(at));
        assert_eq!(
            b.idle_wait(at + ACTIVE_AFTER_INPUT - Duration::from_millis(1)),
            ACTIVE_PING_INTERVAL
        );
        assert_eq!(b.idle_wait(at + ACTIVE_AFTER_INPUT), IDLE_PING_INTERVAL);
    }
}

#[test]
fn the_longer_typing_interval_ends_when_the_keyboard_leaves() {
    let out = Outbox::default();
    for e in [
        Event::Key(30, true),
        Event::Key(30, false),
        Event::ReleaseMouse,
    ] {
        assert!(out.push(e));
        assert_eq!(out.next(), Some(e));
    }
    let at = out.buffer.lock().last_key.unwrap();
    assert_eq!(
        out.buffer.lock().idle_wait(at + ACTIVE_AFTER_INPUT),
        ACTIVE_PING_INTERVAL
    );
    assert_eq!(
        out.buffer.lock().idle_wait(at + ACTIVE_AFTER_KEY),
        IDLE_PING_INTERVAL
    );

    // Pointer activity can keep its own short interval, but it doesn't
    // restart the longer one. Losing keyboard focus cancels the latter.
    assert!(out.push(Event::Move(6, 91)));
    assert_eq!(out.next(), Some(Event::Move(6, 91)));
    assert_eq!(out.buffer.lock().last_key, Some(at));
    assert!(out.push(Event::ReleaseKeys));
    assert_eq!(out.next(), Some(Event::ReleaseKeys));
    let b = out.buffer.lock();
    assert!(b.last_key.is_none());
    assert_eq!(
        b.idle_wait(b.last_activity.unwrap() + ACTIVE_AFTER_INPUT),
        IDLE_PING_INTERVAL
    );
}

#[test]
fn preview_chunks_yield_to_keyboard_and_mouse() {
    let out = Outbox::default();
    out.pictures(
        VecDeque::from([vec![0, 0, 2, 2, 0, 9], vec![0, 0, 2, 2, 1, 8]]),
        false,
    );
    assert!(matches!(out.packet(), Some(Packet::Picture(_))));
    out.push(Event::Key(32, true));
    out.push(Event::Key(32, false));
    out.push(Event::Move(7, 9));
    out.pictures(VecDeque::from([vec![0, 0, 2, 0]]), true);
    assert_eq!(out.next(), Some(Event::Key(32, true)));
    assert_eq!(out.next(), Some(Event::Key(32, false)));
    assert_eq!(out.next(), Some(Event::Move(7, 9)));
    assert!(matches!(out.packet(),Some(Packet::Picture(data)) if data[4]==1));
}
fn device(id: &str, side: &str, w: i32, h: i32) -> Device {
    Device {
        id: id.into(),
        side: side.into(),
        w,
        h,
        ..Default::default()
    }
}
fn desk() -> Router {
    Router::new(device(LOCAL, "", 1920, 1080))
}
fn connect(r: &mut Router, side: &str) -> Arc<Outbox> {
    let o = Arc::new(Outbox::default());
    r.connect(device(side, side, 1280, 720), o.clone());
    o
}

#[test]
fn four_edges_scale_and_return_once() {
    for (side, x, y, dx, dy, rx, ry, hx, hy) in [
        ("left", 0, 540, -1, 0, 1273, 360, 6, 540),
        ("right", 1919, 540, 1, 0, 6, 360, 1913, 540),
        ("up", 960, 0, 0, -1, 640, 713, 960, 6),
        ("down", 960, 1079, 0, 1, 640, 6, 960, 1073),
    ] {
        let mut r = desk();
        let out = connect(&mut r, side);
        assert!(!r.motion(x, y, -dx, -dy));
        assert!(r.motion(x, y, dx, dy));
        assert_eq!(r.focus.mouse, side);
        assert_eq!(r.focus.keyboard, side);
        assert_eq!(out.next(), Some(Event::Move(rx, ry)));
        r.motion(0, 0, -dx * 10, -dy * 10);
        assert_eq!(r.poll(), (false, false, Some((hx, hy))));
        assert_eq!(r.poll().2, None);
    }
}
#[test]
fn independent_destinations_unplug_and_repeat() {
    let mut r = desk();
    let left = connect(&mut r, "left");
    let right = connect(&mut r, "right");
    r.split(true);
    r.target("keyboard", "left").unwrap();
    r.motion(1919, 300, 5, 0);
    assert!(r.input(Event::Key(29, true)));
    assert!(r.input(Event::Button(1, true)));
    r.motion(0, 0, -5000, 5000);
    assert_eq!(left.next(), Some(Event::Key(29, true)));
    assert_eq!(right.next(), Some(Event::Move(6, 200)));
    assert_eq!(right.next(), Some(Event::Button(1, true)));
    assert_eq!(right.next(), Some(Event::Move(0, 719)));
    r.disconnect("right");
    assert_eq!(r.focus.mouse, LOCAL);
    assert_eq!(r.focus.keyboard, LOCAL);
    assert_eq!(left.next(), Some(Event::ReleaseKeys));
    assert!(r.input(Event::Key(29, true)));
    assert!(r.input(Event::Key(29, false)));
    assert!(!r.input(Event::Key(29, true)));
    assert!(r.target("mouse", "right").is_err());
}
#[test]
fn local_holds_pin_and_return_shortcuts() {
    let mut r = desk();
    let _p = connect(&mut r, "left");
    for e in [Event::Key(29, true), Event::Button(1, true)] {
        assert!(!r.input(e));
        assert!(!r.motion(0, 10, -5, 0));
        r.input(Event::Key(29, false));
        r.input(Event::Button(1, false));
    }
    r.motion(0, 0, -3, 0);
    let hot = |r: &mut Router, k| {
        for down in [true, true, false] {
            assert!(r.input(Event::Key(k, down)))
        }
    };
    hot(&mut r, 87);
    r.motion(0, 0, 20, 0);
    assert!(r.focus.split);
    assert_eq!(r.focus.keyboard, "left");
    assert_eq!(r.focus.mouse, LOCAL);
    hot(&mut r, 88);
    assert_eq!(r.focus.keyboard, LOCAL);
    assert!(!r.focus.split);
}

#[test]
fn smart_defers_until_click_even_after_a_pause() {
    let mut r = desk();
    let _q = connect(&mut r, "right");
    assert!(!r.input(Event::Key(30, true)));
    r.motion(1919, 400, 1, 0);
    assert_eq!(r.focus.keyboard, LOCAL);
    assert_eq!(r.focus.mouse, "right");
    // A click while still holding a key cannot migrate the chord.
    r.input(Event::Button(1, true));
    r.input(Event::Button(1, false));
    assert_eq!(r.focus.keyboard, LOCAL);
    r.input(Event::Key(30, false));
    r.keyboard
        .set_typing_time(Some(Instant::now() - Duration::from_secs(10)));
    r.input(Event::Wheel(0, 1));
    r.motion(0, 0, 45, 40);
    assert!(!r.input(Event::Key(31, true)));
    r.input(Event::Key(31, false));
    assert_eq!(r.focus.keyboard, LOCAL);
    r.input(Event::Button(1, true));
    r.input(Event::Button(1, false));
    assert_eq!(r.focus.keyboard, "right");
    r.input(Event::Key(30, true));
    r.input(Event::Key(30, false));
    r.motion(0, 0, -200, 0);
    assert_eq!(r.focus.mouse, LOCAL);
    assert_eq!(r.focus.keyboard, "right");
    assert!(!r.input(Event::Button(1, true)));
    assert_eq!(r.focus.keyboard, LOCAL);
}

#[test]
fn host_click_reclaims_an_unpinned_keyboard_with_an_outstanding_remote_press() {
    for mode in [Follow::Smart, Follow::Click, Follow::Always] {
        let mut r = desk();
        r.follow(mode);
        let other = connect(&mut r, "left");
        let peer = connect(&mut r, "down");
        assert!(r.motion(960, 1079, 0, 5));
        for down in [true, false] {
            assert!(r.input(Event::Button(1, down)));
        }
        assert!(r.input(Event::Key(30, true)));
        assert!(r.motion(0, 0, 0, -20));
        assert!(r.poll().2.is_some());
        assert_eq!(r.focus.mouse, LOCAL);
        if mode != Follow::Always {
            assert_eq!(r.focus.keyboard, "down");
        }
        // Simulate a delayed or lost up. No network reader drains the output
        // before the user clicks a local text field.
        for down in [true, false] {
            assert!(!r.input(Event::Button(1, down)));
        }
        assert_eq!(r.focus, Focus::default());
        assert!(!r.input(Event::Key(31, true)));
        assert!(!r.input(Event::Key(31, false)));
        // Never turn a typematic repeat into a fresh stroke on another desk.
        assert!(r.input(Event::Key(30, true)));
        let queued: Vec<_> = peer.buffer.lock().events.drain(..).collect();
        assert!(matches!(
            queued.as_slice(),
            [
                Event::Move(..),
                Event::Button(1, true),
                Event::Button(1, false),
                Event::Key(30, true),
                Event::ReleaseMouse,
                Event::ReleaseKeys
            ]
        ));
        // A cancelled stroke awaiting its physical up must not lock out the
        // next handoff or let the old repeat through to a third computer.
        r.keyboard.set_typing_time(None);
        assert!(r.motion(0, 540, -5, 0));
        for down in [true, false] {
            assert!(r.input(Event::Button(1, down)));
        }
        assert_eq!(r.focus.keyboard, "left");
        assert!(r.input(Event::Key(30, true)));
        assert!(r.input(Event::Key(30, false)));
        for down in [true, false] {
            assert!(r.input(Event::Key(30, down)));
        }
        assert_eq!(
            other
                .buffer
                .lock()
                .events
                .iter()
                .filter(|e| matches!(e, Event::Key(..)))
                .count(),
            2
        );
    }
}

#[test]
fn local_reclaim_respects_pins_chords_and_pointer_intent() {
    let mut r = desk();
    let peer = connect(&mut r, "down");
    assert!(r.motion(960, 1079, 0, 4));
    assert!(r.input(Event::Key(29, true)));
    assert!(r.motion(0, 0, 0, -20));
    assert!(r.poll().2.is_some());
    assert!(!r.input(Event::Wheel(0, 1)));
    for down in [true, false] {
        assert!(!r.input(Event::Button(3, down)));
    }
    assert_eq!(r.focus.keyboard, "down");
    r.split(true);
    for down in [true, false] {
        assert!(!r.input(Event::Button(1, down)));
    }
    assert_eq!(r.focus.keyboard, "down");
    assert!(r.input(Event::Key(29, false)));
    assert!(!peer.buffer.lock().events.contains(&Event::ReleaseKeys));
    r.split(false);
    assert!(!r.input(Event::Key(29, true)));
    assert!(!r.motion(960, 1079, 0, 4));
    assert!(!r.input(Event::Key(29, false)));
}

#[test]
fn all_policies_and_manual_override() {
    for (mode, recent, follow) in [
        (Follow::Smart, true, false),
        (Follow::Smart, false, true),
        (Follow::Click, false, false),
        (Follow::Always, true, true),
    ] {
        let mut r = desk();
        let _q = connect(&mut r, "right");
        r.follow(mode);
        r.input(Event::Key(30, true));
        r.input(Event::Key(30, false));
        if !recent {
            r.keyboard
                .set_typing_time(Some(Instant::now() - Duration::from_millis(901)))
        }
        r.motion(1919, 500, 4, 0);
        r.input(Event::Wheel(0, 1));
        assert_eq!(r.focus.keyboard == "right", follow);
        r.input(Event::Button(1, true));
        r.input(Event::Button(1, false));
        assert_eq!(r.focus.keyboard, "right");
        r.target("keyboard", LOCAL).unwrap();
        r.input(Event::Button(1, true));
        r.input(Event::Button(1, false));
        assert!(r.focus.split);
        assert_eq!(r.focus.keyboard, LOCAL);
        r.split(false);
        assert_eq!(r.focus.keyboard, "right");
        assert_eq!(r.policy, mode);
    }
}
#[test]
fn mode_changes_respect_a_pin_and_pending_click() {
    let mut r = desk();
    let _q = connect(&mut r, "right");
    r.follow(Follow::Click);
    r.motion(1919, 300, 5, 0);
    r.follow(Follow::Smart);
    assert_eq!(r.focus.keyboard, LOCAL);
    r.follow(Follow::Always);
    assert_eq!(r.focus.keyboard, "right");
    r.target("keyboard", LOCAL).unwrap();
    for mode in [Follow::Smart, Follow::Click, Follow::Always] {
        r.follow(mode);
        assert!(r.focus.split);
        assert_eq!(r.focus.keyboard, LOCAL);
        assert_eq!(r.focus.mouse, "right");
    }
    r.split(false);
    assert_eq!(r.focus.keyboard, "right");
}
#[test]
fn coalescing_keeps_transition_order_and_fails_local() {
    let mut r = desk();
    let q = connect(&mut r, "right");
    r.motion(1919, 0, 1, 0);
    for _ in 0..10 {
        r.motion(0, 0, 10, 2);
    }
    r.input(Event::Button(1, true));
    r.motion(0, 0, 10, 10);
    assert_eq!(q.next(), Some(Event::Move(6, 0)));
    assert_eq!(q.next(), Some(Event::Move(106, 20)));
    assert_eq!(q.next(), Some(Event::Button(1, true)));
    assert_eq!(q.next(), Some(Event::Move(116, 30)));
    for _ in 0..257 {
        r.input(Event::Wheel(0, 1));
    }
    assert_eq!(r.focus, Focus::default());
}
#[test]
fn input_validation() {
    let d = device(LOCAL, "", 1920, 1080);
    for e in [
        Event::Move(-1, 0),
        Event::Move(1920, 13),
        Event::Key(1000, true),
        Event::Button(4, true),
        Event::Wheel(i32::MIN, 0),
    ] {
        assert!(!e.valid(&d))
    }
    assert!(!valid_name("device\u{202e}txt"));
    assert!(!valid_name("  "));
}

#[test]
fn row_crosses_between_peers_without_a_host_warp_and_recovers_if_bridge_leaves() {
    for follow in [Follow::Smart, Follow::Always, Follow::Click] {
        let mut r = desk();
        r.follow(follow);
        let one = connect(&mut r, "right");
        let two = connect(&mut r, "left");
        let origin = Position { x: -1555, y: 234 };
        r.positions(Positions::from([
            (LOCAL.into(), origin),
            ("right".into(), origin.step("right")),
            ("left".into(), origin.step("right").step("right")),
        ]));
        assert!(r.motion(1919, 540, 6, 0));
        assert_eq!(one.next(), Some(Event::Move(6, 360)));
        assert!(r.motion(0, 0, 1500, 0));
        assert_eq!(r.focus.mouse, "left");
        assert_eq!(
            r.focus.keyboard,
            if follow == Follow::Click {
                LOCAL
            } else {
                "left"
            }
        );
        assert_eq!(one.next(), Some(Event::ReleaseMouse));
        if follow != Follow::Click {
            assert_eq!(one.next(), Some(Event::ReleaseKeys));
        }
        assert_eq!(two.next(), Some(Event::Move(6, 360)));
        assert_eq!(r.poll().2, None);
        r.motion(0, 0, -9, 0);
        assert_eq!(r.focus.mouse, "right");
        assert_eq!(one.next(), Some(Event::Move(1273, 360)));
        r.motion(0, 0, -1500, 0);
        assert_eq!(r.poll(), (false, false, Some((1913, 540))));
        r.motion(1919, 20, 6, 0);
        r.motion(0, 0, 1500, 0);
        r.disconnect("right");
        assert_eq!(r.focus, Focus::default());
        r.poll();
        // Re-entering now takes the next accessible screen on that side.
        assert!(r.motion(1919, 540, 6, 0));
        assert_eq!(r.focus.mouse, "left");
    }
}

#[test]
fn offset_edges_project_the_shared_segment_and_leave_gaps_closed() {
    let mut r = desk();
    let lower = connect(&mut r, "down");
    let mut moved = r.positions.clone();
    moved.insert("down".into(), Position { x: 1000, y: 500 });
    r.positions(moved);
    assert!(!r.motion(1919, 300, 1, 0));
    r.motion(1919, 540, 1, 0);
    assert_eq!(lower.next(), Some(Event::Move(6, 0)));
    r.motion(0, 0, -12, 610);
    assert_eq!(r.focus.mouse, "down");
    r.motion(0, 0, -5, -610);
    assert_eq!(r.poll().2, Some((1913, 540)));
    let upper = connect(&mut r, "up");
    let mut moved = r.positions.clone();
    moved.insert("up".into(), Position { x: 1000, y: -500 });
    r.positions(moved);
    r.motion(1919, 0, 1, 0);
    assert_eq!(upper.next(), Some(Event::Move(6, 360)));
    r.split(true);
    r.motion(0, 0, 0, 400);
    assert_eq!(r.focus.mouse, "down");
    assert_eq!(r.focus.keyboard, "up");
    let mut moved = r.positions.clone();
    moved.insert("up".into(), Position { x: 1001, y: -500 });
    r.positions(moved);
    r.home();
    r.poll();
    assert!(r.motion(1919, 0, 1, 0));
    assert_eq!(r.focus.mouse, "up");
}

#[test]
fn emergency_reclaim_is_repeatable_after_a_missing_shortcut_release() {
    let mut r = desk();
    let out = connect(&mut r, "left");
    for _ in 0..3 {
        r.target("keyboard", "left").unwrap();
        assert!(r.input(Event::Key(88, true)));
        assert_eq!(r.focus, Focus::default());
        assert_eq!(out.next(), Some(Event::ReleaseKeys));
        assert!(r.input(Event::Key(88, true)));
        assert_eq!(out.pending_input(), 0);
    }
    assert!(r.input(Event::Key(88, false)));
    assert!(!r.input(Event::Key(88, true)));
    assert!(!r.input(Event::Key(88, false)));
    assert!(r.input(Event::Key(87, true)));
    assert!(r.input(Event::Key(87, true)));
    assert!(r.focus.split);
    assert!(r.input(Event::Key(87, false)));
    assert!(r.input(Event::Key(87, true)));
    assert!(!r.focus.split);
}

#[test]
fn smart_reconsiders_on_a_new_crossing_but_never_on_a_timer() {
    let mut r = desk();
    let _left = connect(&mut r, "left");
    let _below = connect(&mut r, "down");
    r.motion(960, 1079, 0, 10);
    assert_eq!(r.focus.keyboard, "down");
    for down in [true, false] {
        assert!(r.input(Event::Key(30, down)));
    }
    r.motion(0, 0, 0, -25);
    r.poll();
    assert_eq!(r.focus.keyboard, "down");
    r.keyboard
        .set_typing_time(Some(Instant::now() - Duration::from_secs(5)));
    r.motion(47, 546, -2, 0);
    r.input(Event::Wheel(0, 1));
    assert_eq!(r.focus.keyboard, "down");
    r.motion(0, 546, -4, 0);
    assert_eq!(r.focus.keyboard, "left");
    r.split(true);
    r.motion(0, 0, 20, 0);
    r.poll();
    r.motion(960, 1079, 0, 10);
    assert_eq!(r.focus.mouse, "down");
    for down in [true, false] {
        assert!(r.input(Event::Button(1, down)));
    }
    assert_eq!(r.focus.keyboard, "left");
}

#[test]
fn remote_click_finishes_the_old_stroke_without_migrating_it() {
    for mode in [Follow::Smart, Follow::Click, Follow::Always] {
        let mut r = desk();
        r.follow(mode);
        let below = connect(&mut r, "down");
        let left = connect(&mut r, "left");
        r.motion(960, 1079, 0, 12);
        for down in [true, false] {
            assert!(r.input(Event::Button(1, down)));
        }
        assert!(r.input(Event::Key(30, true)));
        r.motion(0, 0, 0, -25);
        assert!(r.poll().2.is_some());
        r.motion(0, 540, -12, 0);
        for down in [true, false] {
            assert!(r.input(Event::Button(1, down)));
        }
        assert_eq!(r.focus.keyboard, "left");
        assert_eq!(
            below
                .buffer
                .lock()
                .events
                .iter()
                .filter(|e| **e == Event::ReleaseKeys)
                .count(),
            1
        );
        assert!(r.input(Event::Key(30, true)));
        assert!(r.input(Event::Key(30, false)));
        assert!(
            !left
                .buffer
                .lock()
                .events
                .iter()
                .any(|e| matches!(e, Event::Key(..)))
        );
        for down in [true, false] {
            assert!(r.input(Event::Key(30, down)));
        }
        let keys: Vec<_> = left
            .buffer
            .lock()
            .events
            .iter()
            .copied()
            .filter(|e| matches!(e, Event::Key(..)))
            .collect();
        assert_eq!(keys, [Event::Key(30, true), Event::Key(30, false)]);
    }
}

#[test]
fn windows_to_x11_has_a_single_typematic_source_even_while_moving() {
    for os in ["Linux", "macOS", "Windows"] {
        let mut r = desk();
        r.local.os = "Windows".into();
        let out = Arc::new(Outbox::default());
        r.connect(
            Device {
                os: os.into(),
                ..device("peer", "right", 1280, 720)
            },
            out.clone(),
        );
        r.motion(1919, 540, 1, 0);
        assert!(matches!(out.next(), Some(Event::Move(..))));
        assert!(r.input(Event::Key(30, true)));
        assert_eq!(out.next(), Some(Event::Key(30, true)));
        for _ in 0..40 {
            r.motion(0, 0, 1, 0);
            assert!(r.input(Event::Key(30, true)));
            assert!(matches!(out.next(), Some(Event::Move(..))));
            if os == "Linux" {
                assert_eq!(out.pending_input(), 0);
            } else {
                assert_eq!(out.next(), Some(Event::Key(30, true)));
            }
        }
        assert!(r.input(Event::Key(30, false)));
        assert_eq!(out.next(), Some(Event::Key(30, false)));
        for _ in 0..60 {
            for down in [true, false] {
                assert!(r.input(Event::Key(30, down)));
            }
        }
        assert_eq!(out.pending_input(), 120);
        for _ in 0..60 {
            for down in [true, false] {
                assert_eq!(out.next(), Some(Event::Key(30, down)));
            }
        }
    }
}

#[test]
fn a_stalled_writer_cannot_accumulate_an_unbroken_typematic_burst() {
    let mut r = desk();
    let out = connect(&mut r, "right");
    r.target("keyboard", "right").unwrap();
    for _ in 0..512 {
        assert!(r.input(Event::Key(30, true)));
    }
    assert!(r.input(Event::Key(30, false)));
    assert_eq!(out.pending_input(), 2);
    assert_eq!(out.next(), Some(Event::Key(30, true)));
    assert_eq!(out.next(), Some(Event::Key(30, false)));
    assert_eq!(r.focus.keyboard, "right");
}

#[test]
fn pointer_motion_cannot_turn_one_stalled_hold_into_a_keyboard_backlog() {
    let out = Outbox::default();
    let down = Event::Key(30, true);
    let up = Event::Key(30, false);
    assert!(out.push(down));
    for x in 0..512 {
        assert!(out.push(Event::Move(x, 50)));
        assert!(out.push(down));
    }
    // Neither another key nor a click ends this hold. Individual releases
    // and focus changes both start a new stroke, even with a stalled writer.
    let middle = [
        Event::Key(48, true),
        Event::Button(1, true),
        Event::Key(48, false),
        Event::Button(1, false),
    ];
    for event in middle {
        assert!(out.push(event));
        assert!(out.push(down));
    }
    let tail = [up, down, Event::ReleaseKeys, down, up];
    for event in tail {
        assert!(out.push(event));
    }
    assert_eq!(out.pending_input(), 2 + middle.len() + tail.len());
    for event in [down, Event::Move(511, 50)]
        .into_iter()
        .chain(middle)
        .chain(tail)
    {
        assert_eq!(out.next(), Some(event));
    }
    assert_eq!(out.pending_input(), 0);
}

#[test]
fn confirmed_click_return_then_hold_through_windows_and_reclaim() {
    let mut r = desk();
    r.local.os = "Windows".into();
    r.follow(Follow::Click);
    let below = connect(&mut r, "down");
    r.peers.get_mut("down").unwrap().0.os = "Linux".into();
    let left = connect(&mut r, "left");
    let tap = |r: &mut Router| {
        for down in [true, false] {
            r.input(Event::Button(1, down));
        }
    };
    for pass in 0..2 {
        r.motion(960, 1079, 0, 16);
        assert_eq!(r.focus.keyboard, LOCAL);
        tap(&mut r);
        assert_eq!(r.focus.keyboard, "down");
        assert!(r.input(Event::Key(57, true)));
        if pass == 0 {
            assert!(r.input(Event::Key(57, false)));
        } else {
            for _ in 0..141 {
                assert!(r.input(Event::Key(57, true)));
            }
        }
        r.motion(0, 0, 0, -20);
        assert!(r.poll().2.is_some());
        assert_eq!(r.focus.keyboard, "down");
        if pass == 0 {
            tap(&mut r);
        } else {
            r.motion(0, 540, -20, 0);
            tap(&mut r);
            assert_eq!(r.focus.keyboard, "left");
            for _ in 0..30 {
                assert!(r.input(Event::Key(57, true)));
            }
            assert!(r.input(Event::Key(57, false)));
            for down in [true, false] {
                assert!(r.input(Event::Key(57, down)));
            }
            for down in [true, false] {
                assert!(r.input(Event::Key(88, down)));
            }
        }
        assert_eq!(r.focus, Focus::default());
        for down in [true, false] {
            assert!(!r.input(Event::Key(57, down)));
        }
    }
    let count = |q: &Outbox, e| q.buffer.lock().events.iter().filter(|&&v| v == e).count();
    assert_eq!(count(&below, Event::Button(1, true)), 2);
    assert_eq!(count(&below, Event::Key(57, true)), 2);
    assert_eq!(count(&below, Event::ReleaseKeys), 2);
    assert_eq!(count(&left, Event::Key(57, true)), 1);
    assert_eq!(count(&left, Event::Key(57, false)), 1);
}

#[test]
fn pause_releases_only_affected_inputs_and_never_replays_the_hold() {
    let mut r = desk();
    let a = connect(&mut r, "left");
    let b = connect(&mut r, "down");
    r.target("keyboard", "left").unwrap();
    r.target("mouse", "down").unwrap();
    assert!(r.input(Event::Key(57, true)));
    assert!(r.input(Event::Button(1, true)));
    assert_eq!(a.next(), Some(Event::Key(57, true)));
    // An already delivered down needs a release. Repeats still in the
    // writer, including non-contiguous queued input, must not be replayed.
    a.push(Event::Key(57, true));
    a.push(Event::Move(10, 10));
    a.push(Event::Button(2, true));
    a.view_command(vec![7, 8, 9]);
    r.layout(r.positions.clone(), BTreeSet::from(["left".into()]));
    assert_eq!(r.focus.mouse, "down");
    assert_eq!(r.focus.keyboard, LOCAL);
    assert!(!r.focus.split);
    assert!(r.online("left"));
    assert!(r.target("keyboard", "left").is_err());
    assert_eq!(a.next(), Some(Event::ReleaseKeys));
    assert_eq!(a.next(), Some(Event::ReleaseMouse));
    assert!(matches!(a.packet(),Some(Packet::Picture(frame)) if frame==[7,8,9]));
    assert!(!a.push(Event::Key(57, true)));
    assert!(r.input(Event::Key(57, true)));
    assert!(r.input(Event::Key(57, false)));
    assert!(r.input(Event::Button(1, false)));
    assert!(!b.buffer.lock().events.contains(&Event::ReleaseMouse));
    for down in [true, false] {
        assert!(r.input(Event::Button(1, down)));
    }
    assert_eq!(r.focus.keyboard, "down");
    r.layout(r.positions.clone(), BTreeSet::new());
    assert_eq!(r.focus.keyboard, "down");
    assert!(a.buffer.lock().events.is_empty());
    r.layout(r.positions.clone(), BTreeSet::from(["down".into()]));
    assert_eq!(r.focus, Focus::default());
    assert!(b.buffer.lock().events.contains(&Event::ReleaseMouse));
    r.poll();
    assert!(!r.motion(960, 1079, 0, 10));
}

#[test]
fn old_transport_completion_cannot_disconnect_rejoined_device() {
    let mut r = desk();
    let old = connect(&mut r, "right");
    r.finish_peer("right");
    assert!(matches!(
        old.packet(),
        Some(Packet::End(SessionEnd::Disconnect))
    ));
    let new = connect(&mut r, "right");
    r.disconnected("right", &old);
    assert!(r.online("right"));
    r.disconnected("right", &new);
    assert!(!r.online("right"));
}
