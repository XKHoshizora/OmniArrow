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
    r.last_typing = Some(Instant::now() - Duration::from_secs(10));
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
            r.last_typing = Some(Instant::now() - Duration::from_millis(901))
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
        assert!(!r.motion(1919, 540, 6, 0));
    }
}

#[test]
fn offset_edges_project_the_shared_segment_and_leave_gaps_closed() {
    let mut r = desk();
    let lower = connect(&mut r, "down");
    r.positions
        .insert("down".into(), Position { x: 1000, y: 500 });
    assert!(!r.motion(1919, 300, 1, 0));
    r.motion(1919, 540, 1, 0);
    assert_eq!(lower.next(), Some(Event::Move(6, 0)));
    r.motion(0, 0, -12, 610);
    assert_eq!(r.focus.mouse, "down");
    r.motion(0, 0, -5, -610);
    assert_eq!(r.poll().2, Some((1913, 540)));
    let upper = connect(&mut r, "up");
    r.positions
        .insert("up".into(), Position { x: 1000, y: -500 });
    r.motion(1919, 0, 1, 0);
    assert_eq!(upper.next(), Some(Event::Move(6, 360)));
    r.split(true);
    r.motion(0, 0, 0, 400);
    assert_eq!(r.focus.mouse, "down");
    assert_eq!(r.focus.keyboard, "up");
    r.positions
        .insert("up".into(), Position { x: 1001, y: -500 });
    r.home();
    r.poll();
    assert!(!r.motion(1919, 0, 1, 0));
}
