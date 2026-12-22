//! The entire test stays on a local pipe. No consent UI or native capture.
use super::*;
use crate::router::{Focus, Outbox};

fn device(id: &str) -> Device {
    Device {
        id: id.into(),
        os: OS.into(),
        side: "right".into(),
        w: 1920,
        h: 1080,
        ..Default::default()
    }
}
fn host() -> Shared {
    let mut router = Router::new(device(LOCAL));
    router.capture_ready();
    router.connect(device("peer"), Arc::new(Outbox::default()));
    router.request_compatibility(true).unwrap();
    Arc::new(Mutex::new(router))
}

#[test]
fn cancellation_and_start_failure_restore_local_control_without_retrying() {
    let router = host();
    let stop = AtomicBool::new(false);
    let mode = start_with(&router, &stop, |_| Ok(None)).unwrap();
    assert_eq!(mode, Mode::Cancelled);
    router.lock().finish_compatibility(mode);
    assert!(!switch_pending(&router));
    assert!(router.lock().online("peer"));
    assert_eq!(router.lock().focus, Focus::default());
    assert_eq!(
        start_with(&router, &stop, |_| panic!("no retry")).unwrap(),
        Mode::Off
    );
    router.lock().request_compatibility(true).unwrap();
    let error = start_with(&router, &stop, |_| anyhow::bail!("unavailable"));
    assert!(error.is_err());
    router.lock().finish_compatibility(Mode::Failed);
    assert!(!switch_pending(&router));
    let mut r = router.lock();
    r.target("mouse", "peer").unwrap();
    let ticket = r.entry_ticket().unwrap();
    assert!(r.cursor_parked(ticket));
}

#[test]
fn stop_while_waiting_retires_the_pipe_before_a_late_answer() {
    let router = host();
    let r = router.clone();
    let (ready, opened) = mpsc::channel();
    let (finish, wait) = mpsc::channel();
    let (status, rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        start_with(&r, &AtomicBool::new(false), move |id| {
            ready.send(())?;
            wait.recv_timeout(Duration::from_secs(4))?;
            status.send(Pipe::client(std::process::id(), id).is_err())?;
            Ok(None)
        })
    });
    opened.recv_timeout(Duration::from_secs(2)).unwrap();
    router.lock().finish();
    assert_eq!(worker.join().unwrap().unwrap(), Mode::Off);
    finish.send(()).unwrap();
    assert!(rx.recv_timeout(Duration::from_secs(2)).unwrap());
}

struct Simulated;
impl Desktop for Simulated {
    fn size(&self) -> (i32, i32) {
        (1920, 1080)
    }
    fn inject(&mut self, _: Event) -> Result<()> {
        anyhow::bail!("unexpected native input")
    }
    fn capture(&mut self, router: Shared, stop: &AtomicBool, ready: &dyn Fn()) -> Result<()> {
        router.lock().capture_ready();
        ready();
        let limit = Instant::now() + Duration::from_secs(10);
        while !stop.load(Ordering::Acquire) && Instant::now() < limit {
            thread::sleep(Duration::from_millis(5));
        }
        Ok(())
    }
}

#[test]
#[ignore = "child process of component_lifetime; no native capture or elevation"]
fn simulated_component() -> Result<()> {
    let Ok(id) = std::env::var("OA_TEST_PIPE") else {
        return Ok(());
    };
    let mut link = Pipe::client(std::env::var("OA_TEST_PARENT")?.parse()?, &id)?;
    let mut source = Source::default();
    let mut input = Router::new(device(LOCAL));
    source.update(&mut input, link.receive::<Plan>(true)?)?;
    input.target("mouse", "00")?;
    input.target("keyboard", "00")?;
    assert!(input.input(Event::Key(30, true)));
    if std::env::var("OA_TEST_CLOSE")? == "true" {
        link.send(&source.report(&mut input)?)?;
        let _ = link.receive::<Plan>(false)?;
        return Ok(()); // Exit with a key held, without a shutdown message.
    }
    run_owner(
        Box::new(Simulated),
        Arc::new(Mutex::new(input)),
        source,
        link,
    )
}

#[test]
fn component_lifetime_reclaims_input_and_keeps_the_connection() -> Result<()> {
    use std::os::windows::{io::AsHandle, process::CommandExt};
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
    if pipe::elevated()? {
        return Ok(());
    }
    for broken in [false, true] {
        let router = host();
        let r = router.clone();
        let (owner, child) = mpsc::channel();
        let controller = thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                {
                    let mut host = r.lock();
                    if host.compatibility() == Mode::Active {
                        assert_eq!(host.focus.keyboard, "peer");
                        assert_eq!(host.focus.mouse, "peer");
                        if !broken {
                            host.request_compatibility(false).unwrap();
                        }
                        return;
                    }
                }
                assert!(Instant::now() < deadline, "owner never reported");
                thread::sleep(Duration::from_millis(4));
            }
        });
        let result = start_with(&router, &AtomicBool::new(false), move |id| {
            let proc = std::process::Command::new(std::env::current_exe()?)
                .args([
                    "--exact",
                    "native::windows::compatibility::tests::simulated_component",
                    "--ignored",
                    "--test-threads=1",
                ])
                .env("OA_TEST_PIPE", id)
                .env("OA_TEST_PARENT", std::process::id().to_string())
                .env("OA_TEST_CLOSE", broken.to_string())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()?;
            let handle = proc.as_handle().try_clone_to_owned()?;
            owner.send(proc)?;
            Ok(Some(handle))
        });
        controller.join().unwrap();
        let mut proc = child.recv_timeout(Duration::from_secs(2))?;
        assert!(proc.try_wait()?.is_some_and(|code| code.success()));
        let expected = if broken {
            assert_ne!(result.unwrap_err().to_string(), "late shutdown");
            Mode::Failed
        } else {
            assert_eq!(result?, Mode::Off);
            Mode::Off
        };
        let mut r = router.lock();
        r.finish_compatibility(expected);
        assert!(r.online("peer"));
        assert_eq!(r.focus, Focus::default());
        assert_eq!(r.compatibility(), expected);
    }
    Ok(())
}
