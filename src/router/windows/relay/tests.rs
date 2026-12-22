use super::*;

fn machine(id: &str, os: &str, side: &str) -> Device {
    Device {
        id: id.into(),
        name: "never-shared".into(),
        os: os.into(),
        side: side.into(),
        w: 1920,
        h: 1080,
        ..Default::default()
    }
}

fn setup() -> (Router, Router, Source) {
    let local = machine(LOCAL, "Windows", "");
    let mut host = Router::new(local.clone());
    let mut owner = Router::new(local);
    for (id, os, side) in [("mac-id", "macOS", "left"), ("jet-id", "Linux", "down")] {
        let out = Arc::new(Outbox::default());
        out.enable_key_guard();
        host.connect(machine(id, os, side), out);
    }
    host.capture_ready();
    owner.capture_ready();
    let mut source = Source::default();
    host.request_compatibility(true).unwrap();
    let plan = host.relay_plan().unwrap();
    let bytes = serde_json::to_string(&plan).unwrap();
    for private in [
        "mac-id",
        "jet-id",
        "never-shared",
        "Windows",
        "Linux",
        "macOS",
    ] {
        assert!(!bytes.contains(private));
    }
    source
        .update(&mut owner, serde_json::from_str(&bytes).unwrap())
        .unwrap();
    host.accept_relay(source.report(&mut owner).unwrap())
        .unwrap();
    assert_eq!(host.compatibility(), Mode::Active);
    (host, owner, source)
}

#[test]
fn anonymous_owner_refreshes_remote_edges_without_display_names() {
    let (mut host, mut owner, mut source) = setup();
    let out = host.peers["mac-id"].1.clone();
    let (_, geometry) = Geometry::native(vec![[0, 0, 1600, 900], [-320, 900, 1280, 800]]).unwrap();
    host.remap("mac-id", &out, 1, geometry).unwrap();
    assert!(matches!(out.packet(), Some(Packet::Display(_))));
    let plan = serde_json::to_string(&host.relay_plan().unwrap()).unwrap();
    assert!(!plan.contains("mac-id"));
    source
        .update(&mut owner, serde_json::from_str(&plan).unwrap())
        .unwrap();
    assert!(owner.motion(0, 540, -3, 0));
    let ticket = owner.entry_ticket().unwrap();
    assert!(owner.cursor_parked(ticket));
    host.accept_relay(source.report(&mut owner).unwrap())
        .unwrap();
    assert_eq!(host.focus.mouse, "mac-id");
    assert_eq!(out.next(), Some(Event::Move(1913, 450)));
}

#[test]
fn changing_one_display_drops_its_old_clicks_but_preserves_another_keyboard() {
    let (mut host, mut owner, mut source) = setup();
    let left = host.peers["mac-id"].1.clone();
    let below = host.peers["jet-id"].1.clone();
    host.relay_action("target", "keyboard", "jet-id", false)
        .unwrap();
    source
        .update(&mut owner, host.relay_plan().unwrap())
        .unwrap();
    assert!(owner.focus.split);
    assert!(owner.input(Event::Key(30, true)));
    host.accept_relay(source.report(&mut owner).unwrap())
        .unwrap();
    assert_eq!(below.next(), Some(Event::Key(30, true)));
    assert!(owner.motion(0, 540, -3, 0));
    assert!(owner.cursor_parked(owner.entry_ticket().unwrap()));
    assert!(owner.input(Event::Button(1, true)));
    let old = source.report(&mut owner).unwrap();
    owner.motion(0, 0, -5, 10);
    host.remap("mac-id", &left, 1, Geometry::single(800, 600))
        .unwrap();
    host.remap("mac-id", &left, 2, Geometry::single(640, 480))
        .unwrap();
    host.accept_relay(old).unwrap();
    assert!(left.events().is_empty());
    let plan = host.relay_plan().unwrap();
    assert_eq!(plan.changes.len(), 1);
    source.update(&mut owner, plan).unwrap();
    assert_eq!(owner.focus.mouse, LOCAL);
    assert!(owner.input(Event::Key(30, false)));
    host.accept_relay(source.report(&mut owner).unwrap())
        .unwrap();
    assert_eq!(host.focus.keyboard, "jet-id");
    assert_eq!(below.events(), [Event::Key(30, false)]);
    assert_eq!(left.events(), [Event::ReleaseMouse]);
}

#[test]
fn one_session_only_and_no_automatic_elevation() {
    let mut r = Router::new(machine(LOCAL, "Windows", ""));
    assert!(r.request_compatibility(true).is_err());
    r.capture_ready();
    assert!(r.request_compatibility(true).is_err());
    r.connect(machine("peer", "macOS", "left"), Arc::default());
    assert!(!r.can_suggest(1919, 540));
    assert!(r.can_suggest(0, 540));
    r.suggest_compatibility();
    assert_eq!(r.compatibility_display(), Mode::Suggested);
    assert_eq!(r.compatibility(), Mode::Off);
    r.capture.relay.hint = Some(Instant::now() - Duration::from_secs(13));
    assert_eq!(r.compatibility_display(), Mode::Off);
    r.target("keyboard", "peer").unwrap();
    assert!(r.request_compatibility(true).is_err());
    r.home();
    assert!(!r.input(Event::Key(30, true)));
    assert!(r.request_compatibility(true).is_err());
    assert!(!r.input(Event::Key(30, false)));
    r.request_compatibility(true).unwrap();
    assert!(r.request_compatibility(true).is_err());
    r.finish_compatibility(Mode::Cancelled);
    assert_eq!(r.compatibility(), Mode::Cancelled);
    assert!(r.online("peer"));
    r.request_compatibility(true).unwrap();
    r.disconnect("peer");
    assert_eq!(r.compatibility(), Mode::Stopping);
    r.finish_compatibility(Mode::Failed);
    r.connect(machine("peer", "macOS", "left"), Arc::default());
    assert_eq!(r.compatibility(), Mode::Off);
}

#[test]
fn anonymous_owner_keeps_follow_click_repeat_and_f12_semantics() {
    for follow in [Follow::Always, Follow::Smart, Follow::Click] {
        for (id, repeat) in [("jet-id", false), ("mac-id", true)] {
            let (mut host, mut owner, mut source) = setup();
            let out = host.peers[id].1.clone();
            host.follow(follow);
            assert!(host.relay_action("target", "mouse", id, false).unwrap());
            source
                .update(&mut owner, host.relay_plan().unwrap())
                .unwrap();
            assert_eq!(host.focus.mouse, LOCAL);
            let ticket = owner.entry_ticket().unwrap();
            assert!(owner.cursor_parked(ticket));
            host.accept_relay(source.report(&mut owner).unwrap())
                .unwrap();
            assert_eq!(host.focus.mouse, id);
            assert_eq!(
                host.focus.keyboard,
                if follow == Follow::Click { LOCAL } else { id }
            );
            assert_eq!(out.next(), Some(Event::Move(960, 540)));
            for down in [true, false] {
                assert!(owner.input(Event::Button(1, down)));
            }
            assert!(owner.input(Event::Key(30, true)));
            host.accept_relay(source.report(&mut owner).unwrap())
                .unwrap();
            assert_eq!(host.focus.keyboard, id);
            assert_eq!(out.next(), Some(Event::Button(1, true)));
            assert_eq!(out.next(), Some(Event::Button(1, false)));
            assert_eq!(out.next(), Some(Event::Key(30, true)));
            assert!(owner.input(Event::Key(30, true)));
            owner.keyboard_tick();
            host.accept_relay(source.report(&mut owner).unwrap())
                .unwrap();
            if repeat {
                assert_eq!(out.next(), Some(Event::Key(30, true)));
            }
            assert!(matches!(
                out.packet(),
                Some(Packet::Guard(KeySignal::Pulse))
            ));
            assert!(owner.input(Event::Key(30, false)));
            host.accept_relay(source.report(&mut owner).unwrap())
                .unwrap();
            assert_eq!(out.next(), Some(Event::Key(30, false)));
            assert!(owner.input(Event::Key(88, true)));
            host.accept_relay(source.report(&mut owner).unwrap())
                .unwrap();
            assert_eq!(host.focus, Focus::default());
            assert_eq!(out.next(), Some(Event::ReleaseMouse));
            assert_eq!(out.next(), Some(Event::ReleaseKeys));
            assert!(out.buffer.lock().events.is_empty());
        }
    }
}

#[test]
fn local_input_never_crosses_the_pipe_and_reclaim_wins_over_inflight_input() {
    let (mut host, mut owner, mut source) = setup();
    for down in [true, false] {
        assert!(!owner.input(Event::Key(31, down)));
        assert!(source.report(&mut owner).unwrap().items.is_empty());
    }
    host.relay_action("target", "keyboard", "mac-id", false)
        .unwrap();
    source
        .update(&mut owner, host.relay_plan().unwrap())
        .unwrap();
    assert!(owner.input(Event::Key(30, true)));
    let in_flight = source.report(&mut owner).unwrap();
    host.relay_action("home", "", "", false).unwrap();
    host.accept_relay(in_flight).unwrap();
    source
        .update(&mut owner, host.relay_plan().unwrap())
        .unwrap();
    assert_eq!(owner.focus, Focus::default());
    assert_eq!(host.focus, Focus::default());
    for (_, out) in host.peers.values() {
        assert_eq!(out.next(), Some(Event::ReleaseKeys));
        assert_eq!(out.next(), Some(Event::ReleaseMouse));
        assert!(out.buffer.lock().events.is_empty());
    }
}

#[test]
fn replacement_or_shutdown_cannot_inherit_input() {
    let (mut host, mut owner, mut source) = setup();
    owner.target("keyboard", source.slot(1).unwrap()).unwrap();
    assert!(owner.input(Event::Key(30, true)));
    let in_flight = source.report(&mut owner).unwrap();
    let old = host.peers["jet-id"].1.clone();
    let new = Arc::new(Outbox::default());
    host.connect(machine("jet-id", "Linux", "down"), new.clone());
    host.disconnected("jet-id", &old);
    host.accept_relay(in_flight).unwrap();
    source
        .update(&mut owner, host.relay_plan().unwrap())
        .unwrap();
    assert_eq!(host.focus, Focus::default());
    assert_eq!(new.next(), Some(Event::ReleaseKeys));
    assert_eq!(new.next(), Some(Event::ReleaseMouse));
    assert!(new.buffer.lock().events.is_empty());
    host.request_compatibility(false).unwrap();
    assert!(
        host.accept_relay(source.report(&mut owner).unwrap())
            .is_err()
    );
    host.finish_compatibility(Mode::Failed);
    assert_eq!(host.compatibility(), Mode::Off);
    assert!(host.online("jet-id"));
}

#[test]
fn clock_and_layout_bounds_and_worker_loss_release_control() {
    let (mut host, mut owner, mut source) = setup();
    let mut invalid = host.relay_plan().unwrap();
    invalid.changes.push(Change::Expire(0));
    assert!(source.update(&mut owner, invalid).is_err());
    let mut stale = source.report(&mut owner).unwrap();
    stale.generation += 1;
    assert!(host.accept_relay(stale).is_err());
    let mut bad = source.report(&mut owner).unwrap();
    bad.mouse = 99;
    assert!(host.accept_relay(bad).is_err());
    let mut late = source.report(&mut owner).unwrap();
    late.items
        .push((1, Item::Input(Event::Key(30, true), Enqueue::Normal, 250)));
    assert!(host.accept_relay(late).is_err());
    owner.target("keyboard", source.slot(1).unwrap()).unwrap();
    assert!(owner.input(Event::Key(30, true)));
    host.accept_relay(source.report(&mut owner).unwrap())
        .unwrap();
    assert_ne!(host.focus.keyboard, LOCAL);
    host.finish_compatibility(Mode::Failed);
    assert_eq!(host.focus, Focus::default());
    assert_eq!(host.compatibility(), Mode::Failed);
    assert!(host.online("mac-id"));
    assert!(host.online("jet-id"));
    let out = &host.peers["jet-id"].1;
    assert_eq!(out.next(), Some(Event::ReleaseKeys));
    assert_eq!(out.next(), Some(Event::ReleaseMouse));
    assert!(out.buffer.lock().events.is_empty());
    host.target("keyboard", "mac-id").unwrap();
    assert!(host.input(Event::Key(32, true)));
}
