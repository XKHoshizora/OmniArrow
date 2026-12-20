use super::*;
use crate::router::{Device, Outbox, Router};
use windows_sys::Win32::System::StationsAndDesktops::*;

fn remote() -> (Context, Arc<Outbox>) {
    let mut router = Router::new(Device {
        id: LOCAL.into(),
        os: "Windows".into(),
        w: 1920,
        h: 1080,
        ..Default::default()
    });
    let out = Arc::new(Outbox::default());
    router.connect(
        Device {
            id: "peer".into(),
            os: "Linux".into(),
            side: "down".into(),
            w: 1920,
            h: 1080,
            ..Default::default()
        },
        out.clone(),
    );
    router.target("keyboard", "peer").unwrap();
    (
        Context {
            router: Arc::new(Mutex::new(router)),
            keys: SharedKeys::default(),
            last_event: Cell::new(None),
            fault: Cell::new(false),
            away: Cell::new(false),
        },
        out,
    )
}

#[test]
fn injected_signals_are_neither_forwarded_nor_used_as_liveness() {
    let (ctx, q) = remote();
    assert!(!ctx.handle(&KBDLLHOOKSTRUCT {
        vkCode: VK_A.into(),
        scanCode: 30,
        flags: LLKHF_INJECTED,
        time: 1,
        ..Default::default()
    }));
    assert_eq!(q.pending_input(), 0);
    assert_eq!(ctx.last_event.get(), None);
}

// Private, never switched to the input desktop. All samples are passed
// directly to our state machine, not sent to the OS or any other process.
struct TestDesktop(HDESK, HDESK);
impl TestDesktop {
    fn open() -> Self {
        let name: Vec<_> = format!("OA-test-{}\0", std::process::id())
            .encode_utf16()
            .collect();
        // SAFETY: a dedicated test thread without hooks or windows, unique
        // zero-terminated name, no switch or change to the visible desktop.
        unsafe {
            let old = GetThreadDesktop(GetCurrentThreadId());
            assert!(!old.is_null());
            let private = CreateDesktopW(
                name.as_ptr(),
                null(),
                null(),
                0,
                DESKTOP_CREATEWINDOW
                    | DESKTOP_READOBJECTS
                    | DESKTOP_WRITEOBJECTS
                    | DESKTOP_HOOKCONTROL,
                null(),
            );
            assert!(!private.is_null());
            let guard = Self(old, private);
            assert_ne!(SetThreadDesktop(private), 0);
            guard
        }
    }
}
impl Drop for TestDesktop {
    fn drop(&mut self) {
        // SAFETY: all test windows/hooks have been dropped before this guard.
        unsafe {
            SetThreadDesktop(self.0);
            CloseDesktop(self.1);
        }
    }
}

#[test]
#[ignore = "Win32 desktop session only, no hardware or OS input injection"]
fn qa_capture_recovery() {
    thread::spawn(|| {
        // Check a real desktop transition on this test thread only.
        assert!(input_desktop::receiving_input());
        let _desktop = TestDesktop::open();
        assert!(!input_desktop::receiving_input());
        let (ctx, q) = remote();
        let initial = monitor::Watch::start().expect("registration fixture");
        assert!(initial.is_registered());
        let mut listener = Listener::new().unwrap();
        let interrupt = |l: &Listener| {
            // SAFETY: deliberately invalidate only this test's hook.
            assert_ne!(unsafe { UnhookWindowsHookEx(l.hook.0) }, 0);
        };
        interrupt(&listener);
        listener.check(&ctx, false).unwrap();
        assert!(listener.monitor.as_ref().unwrap().is_registered());
        assert!(!initial.is_registered());
        assert_eq!(ctx.router.lock().focus.keyboard, "peer");
        assert!(!ctx.router.lock().recently_recovered());
        assert_eq!(q.pending_input(), 0);
        let down = KBDLLHOOKSTRUCT { vkCode: VK_A.into(), scanCode: 30, time: 5, ..Default::default() };
        assert!(ctx.handle(&down));
        assert_eq!(q.next(), Some(Event::Key(30,true)));
        // Unrelated timing on a healthy registration is not a failure.
        listener.check(&ctx, true).unwrap();
        assert_eq!(ctx.router.lock().focus.keyboard, "peer");
        assert_eq!(q.pending_input(), 0);
        interrupt(&listener);
        listener.check(&ctx, true).unwrap();
        assert_eq!(ctx.router.lock().focus.keyboard, LOCAL);
        assert!(ctx.router.lock().recently_recovered());
        assert!(listener.monitor.is_none());
        assert!(initial.is_registered());
        assert_eq!(q.next(), Some(Event::ReleaseKeys));
        assert!(ctx.handle(&down));
        assert!(ctx.handle(&KBDLLHOOKSTRUCT {flags: LLKHF_UP, ..down}));
        assert_eq!(q.pending_input(), 0);
        ctx.router.lock().target("keyboard","peer").unwrap();
        listener.check(&ctx, false).unwrap();
        assert!(!ctx.router.lock().recently_recovered());
        assert!(ctx.handle(&down));
        assert!(ctx.handle(&KBDLLHOOKSTRUCT {flags: LLKHF_UP, ..down}));
        assert_eq!(q.next(), Some(Event::Key(30,true)));
        assert_eq!(q.next(), Some(Event::Key(30,false)));
        assert_eq!(q.pending_input(), 0);
        let r = ctx.router.lock();
        let t=std::time::Instant::now();
        assert!(ctx.handle(&down));
        let elapsed=t.elapsed();
        drop(r);
        assert!(ctx.fault.get());
        listener.check(&ctx,false).unwrap();
        assert_eq!(ctx.router.lock().focus.keyboard, LOCAL);
        assert_eq!(q.next(),Some(Event::ReleaseKeys));
        assert_eq!(q.pending_input(),0);
        assert!(elapsed < Duration::from_millis(250));
        eprintln!("QA_OBSERVATION silent_handoff=1 withheld_mismatch=1 released=1 replayed=0 resumed=1 lock_budget_us={}",elapsed.as_micros());
    }).join().unwrap();
}

#[test]
fn contention_never_uses_the_previous_focus_to_decide_a_stroke() {
    let (ctx, q) = remote();
    let press = KBDLLHOOKSTRUCT {
        vkCode: VK_A.into(),
        scanCode: 30,
        time: 10,
        ..Default::default()
    };
    ctx.fault.set(true);
    // The pointer has crossed, but the thread's previous snapshot was local.
    assert!(!ctx.away.get());
    assert!(ctx.handle(&press));
    let mut r = ctx.router.lock();
    r.capture_interrupted(ctx.keys.lock().held());
    assert_eq!(r.focus.keyboard, LOCAL);
    drop(r);
    ctx.fault.set(false);
    assert!(ctx.handle(&press));
    assert!(ctx.handle(&KBDLLHOOKSTRUCT {
        flags: LLKHF_UP,
        ..press
    }));
    assert_eq!(q.next(), Some(Event::ReleaseKeys));
    assert_eq!(q.pending_input(), 0);

    // An up for a key that Windows owns must still reach Windows, including
    // when a manual keyboard change and a busy router coincide.
    assert!(!ctx.handle(&press));
    ctx.router.lock().target("keyboard", "peer").unwrap();
    ctx.away.set(true);
    ctx.fault.set(true);
    assert!(!ctx.handle(&KBDLLHOOKSTRUCT {
        flags: LLKHF_UP,
        ..press
    }));
    let mut r = ctx.router.lock();
    r.capture_interrupted(ctx.keys.lock().held());
    assert_eq!(ctx.keys.lock().held().count(), 0);
    assert_eq!(q.next(), Some(Event::ReleaseKeys));
    assert_eq!(q.pending_input(), 0);
    assert!(r.motion(960, 1079, 0, 5));
    assert_eq!(r.focus.keyboard, "peer");
}

#[test]
fn losing_the_desktop_finishes_held_input_and_does_not_resume_the_old_stroke() {
    let (ctx, q) = remote();
    let mut guard = input_desktop::Access::default();
    let key = KBDLLHOOKSTRUCT {
        vkCode: VK_A.into(),
        scanCode: 30,
        ..Default::default()
    };
    assert!(ctx.handle(&key));
    assert_eq!(q.next(), Some(Event::Key(30, true)));
    guard.observe(false, &ctx.router, &ctx.keys);
    guard.observe(false, &ctx.router, &ctx.keys);
    assert!(ctx.router.lock().recently_recovered());
    assert_eq!(ctx.keys.lock().held().count(), 0);
    assert_eq!(q.next(), Some(Event::ReleaseKeys));
    assert_eq!(q.pending_input(), 0);
    guard.observe(true, &ctx.router, &ctx.keys);
    assert_eq!(ctx.router.lock().focus.keyboard, LOCAL);
    assert!(!ctx.handle(&KBDLLHOOKSTRUCT {
        vkCode: VK_LSHIFT.into(),
        scanCode: 42,
        ..Default::default()
    }));
    guard.observe(false, &ctx.router, &ctx.keys);
    guard.observe(true, &ctx.router, &ctx.keys);
    assert!(ctx.router.lock().motion(960, 1079, 0, 6));
    assert!(matches!(q.next(), Some(Event::Move(..))));
    assert!(ctx.handle(&key));
    assert!(ctx.handle(&KBDLLHOOKSTRUCT {
        flags: LLKHF_UP,
        ..key
    }));
    assert_eq!(q.next(), Some(Event::Key(30, true)));
    assert_eq!(q.next(), Some(Event::Key(30, false)));
    assert_eq!(q.pending_input(), 0);
}
