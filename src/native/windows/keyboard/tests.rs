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
        let _desktop = TestDesktop::open();
        let (ctx, q) = remote();
        q.enable_key_guard();
        let mut listener = Listener::new().unwrap();
        listener.check(&ctx, false).unwrap();
        assert!(listener.timer.is_none());
        listener.timing = Some(keys::RepeatTiming {
            first: Duration::from_millis(380),
            next: Duration::from_millis(180),
        });
        let press = KBDLLHOOKSTRUCT {
            vkCode: VK_A.into(),
            scanCode: 30,
            time: 9,
            ..Default::default()
        };
        assert!(ctx.handle(&press));
        assert_eq!(q.next(), Some(Event::Key(30, true)));
        let started = Instant::now();
        let mut renewals = 0;
        let mut msg = MSG::default();
        // Only process this private thread's ordinary timer/notification
        // queue. There is no SendInput and no visible test window.
        while started.elapsed() < Duration::from_secs(2) && q.pending_input() == 0 {
            // SAFETY: writable MSG. Each borrowed message is consumed once.
            if unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } == 0 {
                thread::sleep(Duration::from_millis(2));
                continue;
            }
            if listener.heartbeat(&ctx, &msg).unwrap()
                && msg.message == WM_TIMER
                && q.pending_input() == 0
            {
                assert!(matches!(
                    q.packet(),
                    Some(crate::router::Packet::Guard(
                        crate::router::KeySignal::Pulse
                    ))
                ));
                renewals += 1;
            }
        }
        assert!(renewals > 0);
        assert!(listener.timer.is_none());
        assert_eq!(q.next(), Some(Event::Key(30, false)));
        assert_eq!(ctx.router.lock().focus.keyboard, "peer");
        assert!(ctx.router.lock().recently_released_keys());
        assert!(ctx.handle(&KBDLLHOOKSTRUCT {
            flags: LLKHF_UP,
            ..press
        }));
        assert_eq!(q.pending_input(), 0);
        eprintln!(
            "QA_OBSERVATION genuine_timer_pulses={renewals} missing_up_released=1 idle_timer=0"
        );
    })
    .join()
    .unwrap();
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
        assert!(ctx.handle(&KBDLLHOOKSTRUCT {flags: LLKHF_UP, ..down}));
        // Same peer, no missed raw-input hint and no change in keyboard
        // destination. Reproduce silent removal between two text fields
        // without installing any hook on the user's visible desktop.
        {
            let mut r=ctx.router.lock();
            r.target("mouse","peer").unwrap();
            r.target("keyboard","peer").unwrap();
        }
        assert!(matches!(q.next(),Some(Event::Move(..))));
        listener.check(&ctx,false).unwrap();
        interrupt(&listener);
        let before=listener.epoch;
        thread::sleep(Duration::from_millis(1050));
        ctx.router.lock().primary_click();
        listener.check(&ctx,false).unwrap();
        assert_ne!(before,listener.epoch);
        assert!(!listener.hook.0.is_null());
        assert_eq!(ctx.router.lock().focus.keyboard, "peer");
        assert!(!ctx.router.lock().recently_recovered());
        assert!(ctx.handle(&KBDLLHOOKSTRUCT {vkCode:VK_B.into(),scanCode:48,time:11,..Default::default()}));
        assert!(ctx.handle(&KBDLLHOOKSTRUCT {vkCode:VK_B.into(),scanCode:48,flags:LLKHF_UP,time:12,..Default::default()}));
        assert_eq!(q.next(),Some(Event::Key(48,true)));
        assert_eq!(q.next(),Some(Event::Key(48,false)));
        assert_eq!(q.pending_input(),0);
        // The OS decides when to recycle handle values. Successful removal
        // proves the replacement was live, independent of the numeric value.
        interrupt(&listener);
        listener.hook.0=null_mut();
        eprintln!("QA_OBSERVATION silent_same_target_rearm=1 repeat_after_release=0");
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

#[test]
fn delayed_capture_never_becomes_a_fresh_press_and_does_not_disable_reclaim() {
    let (ctx, out) = remote();
    let press = KBDLLHOOKSTRUCT {
        vkCode: VK_A.into(),
        scanCode: 30,
        time: 12,
        ..Default::default()
    };
    assert!(ctx.handle_at(&press, 290));
    assert_eq!(out.next(), Some(Event::ReleaseKeys));
    assert!(ctx.router.lock().recently_released_keys());
    assert_eq!(ctx.router.lock().focus.keyboard, "peer");
    assert!(ctx.handle_at(&press, 12));
    assert!(ctx.handle_at(
        &KBDLLHOOKSTRUCT {
            flags: LLKHF_UP,
            ..press
        },
        481
    ));
    assert_eq!(out.pending_input(), 0);
    // A wrap is not a stall. Neither is a slight negative driver timestamp.
    for (at, now) in [(u32::MAX - 8, 7), (42, 39), (0, 900)] {
        for flags in [0, LLKHF_UP] {
            assert!(ctx.handle_at(
                &KBDLLHOOKSTRUCT {
                    time: at,
                    flags,
                    ..press
                },
                now
            ));
            assert_eq!(out.next(), Some(Event::Key(30, flags == 0)));
        }
    }
    assert!(ctx.handle_at(
        &KBDLLHOOKSTRUCT {
            vkCode: VK_F12.into(),
            scanCode: 88,
            ..press
        },
        300
    ));
    assert_eq!(ctx.router.lock().focus.keyboard, LOCAL);
    assert_eq!(out.next(), Some(Event::ReleaseKeys));
    assert_eq!(out.pending_input(), 0);
    assert!(!ctx.handle_at(&press, 600));
    assert!(!ctx.handle_at(
        &KBDLLHOOKSTRUCT {
            flags: LLKHF_UP,
            ..press
        },
        610
    ));
}
