use super::*;
use crate::console::Console;
use std::{path::Path, sync::LazyLock};
use tempfile::tempdir;
mod continuity;

// Only the test binary can bind the LAN protocol to loopback.
pub(crate) static SERIAL: LazyLock<Mutex<()>> = LazyLock::new(|| Mutex::new(()));
const IP: &str = "127.0.0.1";

#[test]
fn connection_hints_distinguish_the_listener_from_local_access() {
    let refused = connection_problem(ErrorKind::ConnectionRefused, "macOS");
    assert!(refused.contains("启动共享") && !refused.contains("本地网络"));
    for kind in [
        ErrorKind::PermissionDenied,
        ErrorKind::HostUnreachable,
        ErrorKind::TimedOut,
    ] {
        let hint = connection_problem(kind, "macOS");
        assert!(hint.contains("44171") && hint.contains("本地网络"));
        assert!(!connection_problem(kind, "Windows").contains("系统设置"));
    }
}
#[cfg(target_os = "linux")]
mod x11;
type Log = Arc<Mutex<Vec<Event>>>;
struct Fake {
    w: i32,
    h: i32,
    events: Log,
}
impl Desktop for Fake {
    fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }
    fn capture(&mut self, _: Shared, stop: &AtomicBool, ready: &dyn Fn()) -> Result<()> {
        ready();
        while !stop.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(5))
        }
        Ok(())
    }
    fn inject(&mut self, e: Event) -> Result<()> {
        self.events.lock().push(e);
        Ok(())
    }
}
fn do_it(a: &Arc<App>, c: Value) {
    a.command(serde_json::from_value(c).unwrap()).unwrap()
}
pub(crate) fn make(path: &Path, name: &str, os: &str, w: i32, h: i32) -> (Arc<App>, Log) {
    let events: Log = Default::default();
    let out = events.clone();
    let d: Factory = Arc::new(move || {
        Ok(Box::new(Fake {
            w,
            h,
            events: out.clone(),
        }))
    });
    let a = App::with_desktop(path.join(name), d, os, vec![IP.into()]).unwrap();
    do_it(&a, json!({"action":"rename","name":name}));
    (a, events)
}
pub(crate) fn window_fixture(dir: &Path) -> Arc<App> {
    make(dir, "Studio", "Windows", 1920, 1080).0
}
#[track_caller]
pub(crate) fn wait_for(mut check: impl FnMut() -> bool) {
    let start = Instant::now();
    while !check() {
        assert!(
            start.elapsed() < Duration::from_secs(6),
            "timed out waiting for state"
        );
        thread::sleep(Duration::from_millis(10))
    }
}
fn until(a: &App, check: impl Fn(&Value) -> bool) -> Value {
    let start = Instant::now();
    loop {
        let s = a.state();
        if check(&s) {
            return s;
        }
        assert!(
            start.elapsed() < Duration::from_secs(6),
            "state timeout: {s}"
        );
        thread::sleep(Duration::from_millis(10));
    }
}
fn join(c: &Arc<App>) {
    do_it(c, json!({"action":"join","addr":IP}))
}
fn request(h: &Arc<App>, c: &Arc<App>, side: &str) -> Value {
    do_it(h, json!({"action":"invite","addr":IP,"side":side}));
    until(h, |s| s["ready"] == true);
    join(c);
    let a = until(h, |s| s["pair"].is_object());
    let b = until(c, |s| s["pair"].is_object());
    assert_eq!(a["pair"]["code"], b["pair"]["code"]);
    assert_eq!(a["pair"]["code"].as_str().unwrap().len(), 14);
    assert!(
        h.command(Command {
            action: "approve".into(),
            code: "stale".into(),
            ..Default::default()
        })
        .is_err()
    );
    a["pair"].clone()
}
pub(crate) fn pair(h: &Arc<App>, c: &Arc<App>, side: &str) -> String {
    let p = request(h, c, side);
    let approve = json!({"action":"approve","code":p["code"]});
    do_it(c, approve.clone());
    assert_eq!(c.state()["ready"], false);
    do_it(h, approve);
    until(c, |s| s["ready"] == true);
    until(h, |s| s["pair"].is_null());
    p["peer"]["id"].as_str().unwrap().to_string()
}
pub(crate) fn router(a: &App) -> Shared {
    a.inner.lock().run.as_ref().unwrap().live.router.clone()
}

#[test]
fn link_effect_is_local_persists_and_defaults_on_older_configs() {
    let dir = tempdir().unwrap();
    let app = window_fixture(dir.path());
    assert_eq!(app.state()["link_effect"], "breathe");
    assert!(app.state().get("traffic").is_none());
    for choice in ["traffic", "static"] {
        do_it(&app, json!({"action":"linkEffect","link_effect":choice}));
        assert_eq!(app.state()["link_effect"], choice);
        assert_eq!(
            app.snapshot().link_effect,
            Config::load(&app.path).unwrap().link_effect
        );
    }
    let mut legacy = serde_json::to_value(Config::load(&app.path).unwrap()).unwrap();
    legacy.as_object_mut().unwrap().remove("link_effect");
    assert_eq!(
        serde_json::from_value::<Config>(legacy)
            .unwrap()
            .link_effect,
        LinkEffect::Breathe
    );
}

#[test]
#[cfg(windows)]
fn host_preserves_both_sessions_across_rejected_entry_and_capture_restart() {
    use crate::router::Recovery;

    struct Sessions([Arc<App>; 3]);
    impl Drop for Sessions {
        fn drop(&mut self) {
            for app in &self.0 {
                app.stop();
            }
        }
    }
    let _guard = SERIAL.lock();
    let dir = tempdir().unwrap();
    let (h, _) = make(dir.path(), "Desk", "Windows", 3440, 1440);
    let (m, mac) = make(dir.path(), "Notebook", "macOS", 1440, 900);
    let (l, linux) = make(dir.path(), "Board", "Linux", 1920, 1280);
    let _sessions = Sessions([h.clone(), m.clone(), l.clone()]);
    let left = pair(&h, &m, "left");
    let below = pair(&h, &l, "down");
    let host = router(&h);
    let first = router(&m);
    let second = router(&l);
    let positions = h.snapshot().positions;
    let check_sessions = || {
        let s = h.snapshot();
        assert!(s.ready && !s.problem.is_empty());
        assert_eq!(s.focus.mouse, LOCAL);
        assert_eq!(s.focus.keyboard, LOCAL);
        assert_eq!(s.devices.iter().filter(|d| d.online).count(), 2);
    };
    {
        let mut r = host.lock();
        r.capture_ready();
        assert!(r.motion(0, 720, -32, 0));
        let ticket = r.entry_ticket().unwrap();
        assert!(r.reject_entry(ticket));
    }
    check_sessions();
    assert!(mac.lock().is_empty());
    let enter = |target: &str| {
        let mut r = host.lock();
        r.target("mouse", target).unwrap();
        let ticket = r.entry_ticket().unwrap();
        assert!(r.cursor_parked(ticket));
        r.primary_click();
        assert_eq!(r.focus.keyboard, target);
    };
    enter(&below);
    assert!(host.lock().input(Event::Key(30, true)));
    wait_for(|| linux.lock().contains(&Event::Key(30, true)));
    host.lock()
        .capture_failed(Recovery::Retrying, std::iter::empty());
    check_sessions();
    wait_for(|| linux.lock().contains(&Event::Key(30, false)));
    assert!(host.lock().target("keyboard", &left).is_err());
    host.lock().capture_ready();
    enter(&left);
    for down in [true, false] {
        assert!(host.lock().input(Event::Key(31, down)));
    }
    wait_for(|| mac.lock().contains(&Event::Key(31, false)));
    assert!(!linux.lock().contains(&Event::Key(31, true)));
    assert_eq!(h.snapshot().positions, positions);
    assert!(Arc::ptr_eq(&host, &router(&h)));
    assert!(Arc::ptr_eq(&first, &router(&m)));
    assert!(Arc::ptr_eq(&second, &router(&l)));
}

#[test]
fn host_layout_and_owners_follow_drag_click_pin_and_rejoin() {
    let _guard = SERIAL.lock();
    let dir = tempdir().unwrap();
    let (h, _) = make(dir.path(), "Desk", "Windows", 3440, 1440);
    let (m, events) = make(dir.path(), "Notebook", "macOS", 1440, 900);
    let id = pair(&h, &m, "left");
    let controller = m.snapshot().controller.unwrap().id;
    let left = Position { x: -1000, y: 0 };
    wait_for(|| m.snapshot().receiver_offset == Some(left));
    assert_eq!(m.snapshot().focus.keyboard, controller);
    let r = router(&h);
    for (mode, follows) in [
        (Follow::Smart, false),
        (Follow::Click, false),
        (Follow::Always, true),
    ] {
        do_it(&h, json!({"action":"mode","mode":mode}));
        wait_for(|| m.snapshot().mode == mode);
        {
            let mut router = r.lock();
            router.input(Event::Key(30, true));
            router.input(Event::Key(30, false));
            assert!(router.motion(0, 720, -12, 0));
        }
        wait_for(|| {
            let focus = m.snapshot().focus;
            focus.mouse == LOCAL && (focus.keyboard == LOCAL) == follows
        });
        events.lock().clear();
        {
            let mut router = r.lock();
            for e in [
                Event::Button(1, true),
                Event::Button(1, false),
                Event::Key(18, true),
                Event::Key(18, false),
            ] {
                assert!(router.input(e));
            }
        }
        wait_for(|| {
            m.snapshot().focus.keyboard == LOCAL
                && events
                    .lock()
                    .ends_with(&[Event::Key(18, true), Event::Key(18, false)])
        });
        do_it(&h, json!({"action":"target","which":"keyboard","id":LOCAL}));
        wait_for(|| {
            let focus = m.snapshot().focus;
            focus.mouse == LOCAL && focus.keyboard == controller && focus.split
        });
        do_it(&h, json!({"action":"home"}));
        wait_for(|| m.snapshot().focus.mouse == controller && !m.snapshot().focus.split);
        r.lock().poll();
    }
    for (x, y) in [(1000, 0), (0, -1000), (0, 1000), (-1000, 320)] {
        let point = Position { x, y };
        do_it(&h, json!({"action":"layout","id":id,"position":point}));
        wait_for(|| m.snapshot().receiver_offset == Some(point));
    }
    do_it(
        &h,
        json!({"action":"layout","id":LOCAL,"position":{"x":0,"y":320}}),
    );
    wait_for(|| m.snapshot().receiver_offset == Some(left));
    m.stop();
    wait_for(|| !r.lock().online(&id));
    assert_eq!(m.snapshot().receiver_offset, None);
    do_it(&h, json!({"action":"layout","id":id,"side":"down"}));
    join(&m);
    wait_for(|| m.snapshot().receiver_offset == Some(Position { x: 0, y: 1000 }));
    assert_eq!(m.snapshot().positions.len(), 1);
    h.stop();
    m.stop();
}

#[test]
fn three_devices_pin_rejoin_forget_and_disconnect() {
    let _guard = SERIAL.lock();
    let dir = tempdir().unwrap();
    let d = dir.path();
    let (h, _) = make(d, "Studio PC", "Windows", 2560, 1440);
    let (m, mac) = make(d, "MacBook Pro", "macOS", 1728, 1117);
    let (l, linux) = make(d, "DevBox", "Linux", 1920, 1080);
    let mid = pair(&h, &m, "left");
    let lid = pair(&h, &l, "right");
    do_it(&h, json!({"action":"layout","id":mid,"side":"right"}));
    assert_eq!(h.state()["devices"][1]["side"], "left");
    do_it(&h, json!({"action":"split","split":true}));
    do_it(&h, json!({"action":"target","id":mid,"which":"keyboard"}));
    do_it(&h, json!({"action":"target","id":lid,"which":"mouse"}));
    let r = router(&h);
    r.lock().input(Event::Key(29, true));
    r.lock().input(Event::Button(1, true));
    wait_for(|| mac.lock().len() == 1 && linux.lock().len() == 2);
    assert_eq!(*mac.lock(), [Event::Key(29, true)]);
    assert_eq!(
        *linux.lock(),
        [Event::Move(960, 540), Event::Button(1, true)]
    );
    m.stop();
    wait_for(|| linux.lock().len() == 3);
    assert_eq!(mac.lock()[1], Event::Key(29, false));
    assert_eq!(linux.lock()[2], Event::Button(1, false));
    assert_eq!(r.lock().focus.keyboard, LOCAL);
    assert_eq!(r.lock().focus.mouse, LOCAL);
    join(&m);
    until(&h, |s| s["devices"][0]["online"] == true);
    do_it(&h, json!({"action":"forget","id":mid}));
    until(&m, |s| s["role"] == "idle");
    join(&m);
    until(&m, |s| s["role"] == "idle" && s["problem"] != "");
    h.stop();
    until(&l, |s| s["host_paused"] == true);
    l.stop();
    let cfg = Config::load(&h.path).unwrap();
    assert_eq!(cfg.peers.len(), 1);
    assert_eq!(cfg.peers[0].id, lid);
    assert_eq!(cfg.peers[0].side, "left");
}

#[test]
fn either_side_can_reset_trust() {
    let _guard = SERIAL.lock();
    let dir = tempdir().unwrap();
    let (h, _) = make(dir.path(), "Host", "Windows", 1920, 1080);
    let (c, _) = make(dir.path(), "Peer", "Linux", 1280, 720);
    let id = pair(&h, &c, "left");
    do_it(&h, json!({"action":"forget","id":id}));
    until(&c, |s| s["role"] == "idle");
    assert_eq!(pair(&h, &c, "up"), id);
    c.stop();
    until(&h, |s| s["devices"][0]["online"] == false);
    do_it(&c, json!({"action":"forgetHost","addr":IP}));
    join(&c);
    let s = until(&h, |s| s["pair"].is_object());
    let t = until(&c, |s| s["pair"].is_object());
    assert_eq!(s["pair"]["code"], t["pair"]["code"]);
    do_it(&c, json!({"action":"reject","code":t["pair"]["code"]}));
    until(&c, |s| s["role"] == "idle");
    h.stop()
}

#[test]
fn migrating_v1_requires_consent_before_pin_and_reuses_layout() {
    let _guard = SERIAL.lock();
    let dir = tempdir().unwrap();
    let d = dir.path();
    let (h, _) = make(d, "Desk", "Windows", 1920, 1080);
    let (c, _) = make(d, "Laptop", "macOS", 1680, 1050);
    let id = pair(&h, &c, "right");
    c.stop();
    h.stop();
    // Simulate v1 trust on both sides, retaining Noise IDs and layout.
    for app in [&h, &c] {
        let mut i = app.inner.lock();
        i.cfg.signatures.clear();
        i.cfg.save(&app.path).unwrap();
    }
    do_it(&h, json!({"action":"host","addr":IP}));
    until(&h, |s| s["ready"] == true);
    join(&c);
    let a = until(&h, |s| s["pair"].is_object());
    let b = until(&c, |s| s["pair"].is_object());
    assert_eq!(a["pair"]["upgrading"], true);
    assert_eq!(b["pair"]["upgrading"], true);
    assert_eq!(a["pair"]["code"], b["pair"]["code"]);
    assert_eq!(a["devices"][0]["online"], false);
    do_it(&h, json!({"action":"reject","code":a["pair"]["code"]}));
    until(&c, |s| s["role"] == "idle");
    until(&h, |s| s["pair"].is_null());
    assert!(h.inner.lock().cfg.signatures.is_empty());
    assert!(c.inner.lock().cfg.signatures.is_empty());
    join(&c);
    let state = until(&h, |s| s["pair"].is_object());
    until(&c, |s| s["pair"].is_object());
    for app in [&h, &c] {
        do_it(
            app,
            json!({"action":"approve","code":state["pair"]["code"]}),
        );
    }
    until(&c, |s| s["ready"] == true);
    let connected = until(&h, |s| s["devices"][0]["online"] == true);
    assert_eq!(connected["devices"][0]["id"], id);
    assert_eq!(connected["devices"][0]["side"], "right");
    assert!(!connected.to_string().contains("signing_seed"));
    assert_eq!(Config::load(&h.path).unwrap().signatures.len(), 1);
    assert_eq!(Config::load(&c.path).unwrap().signatures.len(), 1);
    c.stop();
    h.stop();
    let (h, _) = make(d, "Desk", "Windows", 1920, 1080);
    let (c, _) = make(d, "Laptop", "macOS", 1680, 1050);
    do_it(&h, json!({"action":"host","addr":IP}));
    until(&h, |s| s["ready"] == true);
    join(&c);
    until(&c, |s| s["ready"] == true);
    assert!(h.state()["pair"].is_null());
    c.stop();
    until(&h, |s| s["devices"][0]["online"] == false);
    // A different signing pin under the same Noise identity cannot be silently replaced.
    let saved = c.inner.lock().cfg.hosts[IP].clone();
    c.inner
        .lock()
        .cfg
        .signatures
        .insert(saved.clone(), "00".repeat(32));
    join(&c);
    let failed = until(&c, |s| s["role"] == "idle");
    assert!(failed["problem"].as_str().unwrap().contains("签名已更改"));
    assert_eq!(c.inner.lock().cfg.signatures[&saved], "00".repeat(32));
    assert!(h.state()["pair"].is_null());
    do_it(&c, json!({"action":"forgetHost","addr":IP}));
    assert!(c.inner.lock().cfg.signatures.is_empty());
    do_it(&h, json!({"action":"forget","id":id}));
    assert!(h.inner.lock().cfg.signatures.is_empty());
    h.stop();
}

#[test]
fn consent_denial_and_changed_identity() {
    let _guard = SERIAL.lock();
    let dir = tempdir().unwrap();
    let d = dir.path();
    let (h, _) = make(d, "First", "Linux", 1280, 720);
    let (c, _) = make(d, "Client", "Linux", 1024, 768);
    for addr in [
        "0.0.0.0",
        "1.2.3.4",
        "224.0.0.1",
        "::1",
        "example.com",
        "10.0.0.1:42",
    ] {
        assert!(
            c.command(Command {
                action: "join".into(),
                addr: addr.into(),
                ..Default::default()
            })
            .is_err()
        )
    }
    let p = request(&h, &c, "up");
    do_it(&h, json!({"action":"reject","code":p["code"]}));
    until(&c, |s| s["role"] == "idle");
    until(&h, |s| s["pair"].is_null());
    assert_eq!(c.state()["hosts"], json!([]));
    assert_eq!(h.state()["devices"], json!([]));
    pair(&h, &c, "down");
    h.stop();
    until(&c, |s| s["host_paused"] == true);
    c.stop();
    let (other, _) = make(d, "Other", "Linux", 1024, 768);
    do_it(&other, json!({"action":"invite","addr":IP,"side":"right"}));
    until(&other, |s| s["ready"] == true);
    join(&c);
    let s = until(&c, |s| s["role"] == "idle");
    assert!(s["problem"].as_str().unwrap().contains("身份已更改"));
    other.stop()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "local browser fixture; invoked by web integration test only"]
async fn browser_consoles() {
    let dir = tempdir().unwrap();
    let mut apps = Vec::new();
    let mut tasks = tokio::task::JoinSet::new();
    for (name, os, w, h) in [
        ("Studio PC", "Windows", 2560, 1440),
        ("MacBook Pro", "macOS", 1728, 1117),
        ("DevBox", "Linux", 1920, 1080),
    ] {
        let (a, _) = make(dir.path(), name, os, w, h);
        apps.push(a.clone());
        let server = Console::bind(a).await.unwrap();
        println!("CONSOLE {}", server.url);
        tasks.spawn(server.run());
    }
    if std::env::var_os("OMNIARROW_LAYOUT").is_some() {
        pair(&apps[0], &apps[1], "left");
        pair(&apps[0], &apps[2], "right");
    }
    tokio::time::timeout(Duration::from_secs(120), tasks.join_next())
        .await
        .unwrap()
        .unwrap()
        .unwrap()
        .unwrap();
    for a in apps {
        a.stop()
    }
}

#[test]
fn layout_persists_a_row_across_reconnect_and_rejects_overlaps_without_mutation() {
    let _guard = SERIAL.lock();
    let dir = tempdir().unwrap();
    let (h, _) = make(dir.path(), "Main", "Windows", 1920, 1080);
    let (m, _) = make(dir.path(), "First", "macOS", 1280, 720);
    let (l, _) = make(dir.path(), "Second", "Linux", 1920, 1080);
    let mid = pair(&h, &m, "right");
    let lid = pair(&h, &l, "right");
    let row = h.snapshot().positions;
    assert_eq!(row[&mid].x, 1000);
    assert_eq!(row[&lid].x, 2000);
    let r = router(&h);
    assert!(r.lock().motion(1919, 20, 12, 0));
    r.lock().motion(0, 0, 1800, 0);
    assert_eq!(r.lock().focus.mouse, lid);
    do_it(
        &h,
        json!({"action":"layout","id":LOCAL,"position":{"x":1000,"y":0}}),
    );
    let updated = h.snapshot().positions;
    assert_eq!(updated[LOCAL].x, 1000);
    assert_eq!(updated[&mid].x, 0);
    // Moving screens must not redirect active input, even across a swap.
    assert_eq!(r.lock().focus.mouse, lid);
    assert_eq!(r.lock().focus.keyboard, lid);
    assert!(
        h.command(Command {
            action: "layout".into(),
            id: LOCAL.into(),
            position: Some(Position { x: 500, y: 0 }),
            ..Default::default()
        })
        .is_err()
    );
    assert_eq!(Config::load(&h.path).unwrap().positions, updated);
    m.stop();
    until(&h, |s| s["devices"][0]["online"] == false);
    join(&m);
    until(&h, |s| s["devices"][0]["online"] == true);
    assert_eq!(h.snapshot().positions, updated);
    do_it(&h, json!({"action":"resetLayout"}));
    assert_eq!(h.snapshot().positions[LOCAL], Position::default());
    h.stop();
    m.stop();
    l.stop();
}

#[test]
fn spacing_history_pause_and_disconnect_have_independent_lifetimes() {
    let _guard = SERIAL.lock();
    let dir = tempdir().unwrap();
    let (h, _) = make(dir.path(), "Desk", "Windows", 1920, 1080);
    let (m, events) = make(dir.path(), "Peer", "Linux", 1280, 720);
    let id = pair(&h, &m, "right");
    let r = router(&h);
    let original = h.snapshot().positions;
    do_it(
        &h,
        json!({"action":"layout","id":id,"position":{"x":5200,"y":0}}),
    );
    assert!(r.lock().motion(1919, 540, 6, 0));
    r.lock().input(Event::Key(57, true));
    wait_for(|| events.lock().contains(&Event::Key(57, true)));
    do_it(&h, json!({"action":"pauseInput","id":id}));
    wait_for(|| m.snapshot().receiver_paused && events.lock().contains(&Event::Key(57, false)));
    assert!(h.snapshot().devices[0].online && m.snapshot().ready);
    assert_eq!(r.lock().focus, Focus::default());
    r.lock().poll();
    assert!(!r.lock().motion(1919, 540, 6, 0));
    assert!(r.lock().input(Event::Key(57, false)));
    assert!(h.snapshot().can_undo);
    do_it(&h, json!({"action":"undoLayout"}));
    assert_eq!(h.snapshot().positions, original);
    assert!(h.snapshot().can_redo);
    do_it(&h, json!({"action":"redoLayout"}));
    assert!(Config::load(&h.path).unwrap().paused.contains(&id));
    let moved = h.snapshot().positions;
    assert_eq!(moved[&id].x, 5200);
    do_it(&h, json!({"action":"disconnect","id":id}));
    wait_for(|| m.snapshot().role == "idle");
    let state = h.snapshot();
    assert!(state.ready && !state.devices[0].online);
    assert_eq!(state.positions, moved);
    join(&m);
    wait_for(|| m.snapshot().receiver_paused);
    assert!(r.lock().target("mouse", &id).is_err());
    do_it(&h, json!({"action":"resumeInput","id":id}));
    wait_for(|| !m.snapshot().receiver_paused);
    assert_eq!(r.lock().focus, Focus::default());
    assert!(r.lock().motion(1919, 540, 6, 0));
    do_it(&h, json!({"action":"forget","id":id}));
    let s = h.snapshot();
    assert!(!s.can_undo && !s.can_redo && s.paused.is_empty());
    h.stop();
    m.stop();
}
