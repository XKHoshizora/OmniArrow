//! Optional input owner for a Windows host with elevated foreground apps.
//! The ordinary process is the only LAN endpoint. This component owns only
//! the existing input backend, for at most one user-approved sharing session.
use super::*;
use crate::router::{
    Device,
    relay::{Mode, Plan, Report, Source},
};
use parking_lot::Mutex;
use std::{
    ffi::OsStr,
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, OwnedHandle},
    },
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{ERROR_CANCELLED, WAIT_OBJECT_0},
    System::{
        Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        Threading::WaitForSingleObject,
    },
    UI::Shell::{SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
};

mod pipe;
#[cfg(test)]
mod tests;
use pipe::Pipe;
pub(super) use pipe::elevated_foreground;

const FLAG: &str = "--input-component";

pub(crate) fn running_elevated() -> bool {
    static ELEVATED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ELEVATED.get_or_init(|| pipe::elevated().unwrap_or(false))
}

pub(crate) fn input_component() -> Option<Result<()>> {
    let mut args = std::env::args_os().skip(1);
    if args.next()?.as_os_str() != OsStr::new(FLAG) {
        return None;
    }
    Some((|| {
        let pid = args.next().and_then(|x| x.to_str()?.parse::<u32>().ok());
        let id = args.next().and_then(|x| x.into_string().ok());
        let (Some(pid), Some(id), None) = (pid, id, args.next()) else {
            anyhow::bail!("invalid request")
        };
        ensure!(pipe::elevated()?, "UAC required");
        let mut link = Pipe::client(pid, &id)?;
        let first = link.receive::<Plan>(true)?;
        let mut desk = open()?;
        let map = desk.refresh()?;
        let size = map.size();
        let mut router = Router::new(Device {
            id: LOCAL.into(),
            os: OS.into(),
            w: size.0,
            h: size.1,
            ..Default::default()
        });
        router.set_local_geometry(map);
        let mut source = Source::default();
        source.update(&mut router, first)?;
        run_owner(desk, Arc::new(Mutex::new(router)), source, link)
    })())
}

fn run_owner(
    mut desk: Box<dyn Desktop>,
    router: Shared,
    mut source: Source,
    mut pipe: Pipe,
) -> Result<()> {
    let stopped = Arc::new(AtomicBool::new(false));
    let (ready, rx) = mpsc::sync_channel(1);
    let control = router.clone();
    let quit = stopped.clone();
    let thread = thread::Builder::new()
        .name("input-owner".into())
        .spawn(move || {
            let result = desk.capture(control, &quit, &|| {
                let _ = ready.try_send(());
            });
            quit.store(true, Ordering::Release);
            result
        })?;
    let result = (|| {
        rx.recv_timeout(Duration::from_secs(3))?;
        loop {
            ensure!(!stopped.load(Ordering::Acquire), "input stopped");
            let report = source.report(&mut router.lock())?;
            pipe.send(&report)?;
            let Some(plan) = pipe.receive::<Option<Plan>>(false)? else {
                return Ok(());
            };
            source.update(&mut router.lock(), plan)?;
            // Real input wakes the writer immediately, including key pulses.
            // A short idle heartbeat bounds both reconfiguration and shutdown.
            thread::park_timeout(Duration::from_millis(32));
        }
    })();
    stopped.store(true, Ordering::Release);
    drop(pipe);
    // On a broken pipe or a stuck native pump the component entry point
    // always terminates this process. No input owner outlives its host.
    let end = Instant::now() + Duration::from_millis(400);
    while !thread.is_finished() && Instant::now() < end {
        thread::sleep(Duration::from_millis(5));
    }
    ensure!(thread.is_finished(), "owner stopped late");
    thread
        .join()
        .map_err(|_| anyhow::anyhow!("input worker"))??;
    result
}

fn wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain([0]).collect()
}

fn request_uac(id: &str) -> Result<Option<OwnedHandle>> {
    let exe = std::env::current_exe()?;
    let path = wide(exe.as_os_str());
    let dir = wide(
        exe.parent()
            .ok_or_else(|| anyhow::anyhow!("path"))?
            .as_os_str(),
    );
    let args = wide(OsStr::new(&format!("{FLAG} {} {id}", std::process::id())));
    // SAFETY: a dedicated, newly created STA thread. The executable is the
    // current image, never a path supplied by a peer, profile or web UI.
    unsafe {
        ensure!(
            CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0,
            "COM"
        );
        let mut launch = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpVerb: windows_sys::core::w!("runas"),
            lpFile: path.as_ptr(),
            lpDirectory: dir.as_ptr(),
            lpParameters: args.as_ptr(),
            nShow: SW_SHOWNORMAL,
            ..Default::default()
        };
        let ok = ShellExecuteExW(&mut launch);
        let error = GetLastError();
        CoUninitialize();
        if ok == 0 && error == ERROR_CANCELLED {
            return Ok(None);
        }
        ensure!(ok != 0, "could not start owner");
        Ok(Some(pipe::owned(launch.hProcess)?))
    }
}

pub(super) fn switch_pending(router: &Shared) -> bool {
    matches!(
        router.lock().compatibility(),
        Mode::Starting | Mode::Stopping
    )
}

pub(super) fn serve(router: &Shared, stop: &AtomicBool) {
    let outcome = start(router, stop).unwrap_or(Mode::Failed);
    router.lock().finish_compatibility(outcome);
}

fn wanted(router: &Shared, stop: &AtomicBool) -> bool {
    !stop.load(Ordering::Acquire)
        && matches!(router.lock().compatibility(), Mode::Starting | Mode::Active)
}

fn start(router: &Shared, stop: &AtomicBool) -> Result<Mode> {
    ensure!(!pipe::elevated()?, "already elevated");
    start_with(router, stop, request_uac)
}

fn start_with(
    router: &Shared,
    stop: &AtomicBool,
    request: impl FnOnce(&str) -> Result<Option<OwnedHandle>> + Send + 'static,
) -> Result<Mode> {
    if !wanted(router, stop) {
        return Ok(Mode::Off);
    }
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| anyhow::anyhow!("random source"))?;
    let id = hex::encode(nonce);
    let mut link = Pipe::bind(&id)?;
    let (tx, rx) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("input-consent".into())
        .spawn(move || {
            let _ = tx.send(request(&id));
        })?;
    // The system owns the consent prompt. Stopping sharing while it is
    // visible closes the endpoint. A later approval cannot arm the helper.
    let child = loop {
        if !wanted(router, stop) {
            return Ok(Mode::Off);
        }
        match rx.recv_timeout(Duration::from_millis(40)) {
            Ok(_) if !wanted(router, stop) => return Ok(Mode::Off),
            Ok(result) => match result? {
                None => return Ok(Mode::Cancelled),
                Some(process) => break process,
            },
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(_) => anyhow::bail!("approval interrupted"),
        }
    };
    let result = (|| {
        link.accept(&child)?;
        forward(&mut link, router, stop)
    })();
    drop(link);
    // SAFETY: this is the exact child process returned by ShellExecuteEx.
    // Give it time to unhook before letting the regular pump start again.
    ensure!(
        unsafe { WaitForSingleObject(child.as_raw_handle(), 1600) } == WAIT_OBJECT_0,
        "late shutdown"
    );
    result
}

fn forward(link: &mut Pipe, router: &Shared, stop: &AtomicBool) -> Result<Mode> {
    let mut first = true;
    let mut next_display = Instant::now();
    while wanted(router, stop) {
        // The helper refreshes its own input coordinates. The ordinary
        // process still publishes the current host dimensions to the board.
        if Instant::now() >= next_display {
            next_display = Instant::now() + DISPLAY_INTERVAL;
            if let Ok(geometry) = metrics().and_then(|mut win| win.refresh()) {
                router.lock().set_local_geometry(geometry);
            }
        }
        let next = router.lock().relay_plan()?;
        link.send(&next)?;
        let report = link.receive::<Report>(first)?;
        first = false;
        if !wanted(router, stop) {
            break;
        }
        router.lock().accept_relay(report)?;
    }
    let _ = link.send(&None::<Plan>);
    Ok(Mode::Off)
}
