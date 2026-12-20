//! The hook thread does no pointer work, I/O or UI updates. A focus change
//! renews the hook before a stale listener can spoil the next handoff.
//! Raw input is an independent liveness signal, never a second input path.
use super::*;
use parking_lot::Mutex;
use std::{
    cell::{Cell, OnceCell},
    sync::{Arc, mpsc},
    thread::{self, JoinHandle},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{ERROR_INVALID_HOOK_HANDLE, GetLastError},
    System::Threading::GetCurrentThreadId,
};

mod monitor;
pub(super) type SharedKeys = Arc<Mutex<keys::Keys>>;
const RECHECK: u32 = WM_APP + 38;

struct Context {
    router: Shared,
    keys: SharedKeys,
    last_event: Cell<Option<u32>>,
    fault: Cell<bool>,
    away: Cell<bool>,
}

thread_local! { static CONTEXT: OnceCell<Context> = const { OnceCell::new() }; }

impl Context {
    fn handle(&self, data: &KBDLLHOOKSTRUCT) -> bool {
        if data.flags & LLKHF_INJECTED != 0 {
            return false;
        }
        self.last_event.set(Some(data.time));
        if !self.fault.get()
            && let Some(mut router) = self.router.try_lock_for(Duration::from_millis(8))
        {
            self.away.set(router.focus.keyboard != LOCAL);
            // Both callbacks take this lock only inside the router lock.
            return self.keys.lock().input(&mut router, data);
        }
        // Never block the system input thread indefinitely. End the stroke
        // outside the callback. Do not type a remote key into a local window.
        if !self.fault.replace(true) {
            // SAFETY: null HWND posts a scalar to this thread's queue.
            unsafe { PostMessageW(null_mut(), RECHECK, 0, 0) };
        }
        self.keys
            .try_lock()
            .map_or(data.flags & LLKHF_UP == 0, |mut keys| {
                keys.interrupted(data)
            })
    }
}

unsafe extern "system" fn hook(n: i32, w: usize, l: isize) -> isize {
    if n == 0 && l != 0 {
        // SAFETY: WH_KEYBOARD_LL guarantees this value during HC_ACTION.
        let data = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        if CONTEXT.with(|slot| slot.get().is_some_and(|ctx| ctx.handle(data))) {
            return 1;
        }
    }
    // SAFETY: pass on the original parameters without retaining the pointer.
    unsafe { CallNextHookEx(null_mut(), n, w, l) }
}

struct Hook(HHOOK);

impl Hook {
    fn install() -> Result<Self> {
        // SAFETY: the process owns the callback and its containing module.
        let h =
            unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(null()), 0) };
        ensure!(!h.is_null(), tr!(windows_hooks));
        Ok(Self(h))
    }

    // Install before retiring the old handle, on the same message thread.
    // A stale handle is evidence of a gap. An unmatched timestamp alone
    // must never force the user home (remappers, key rollover, IMEs).
    fn renew(&mut self) -> Result<bool> {
        let next = Self::install()?;
        // SAFETY: self owns the old registration. GetLastError is read
        // immediately on this same thread if unregistration failed.
        let stale = unsafe {
            if UnhookWindowsHookEx(self.0) != 0 {
                false
            } else {
                ensure!(
                    GetLastError() == ERROR_INVALID_HOOK_HANDLE,
                    tr!(windows_hooks)
                );
                true
            }
        };
        self.0 = null_mut();
        *self = next;
        Ok(stale)
    }
}

impl Drop for Hook {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: owned by this thread until teardown.
            unsafe { UnhookWindowsHookEx(self.0) };
        }
    }
}

pub(super) struct Pump {
    id: u32,
    epoch: u64,
    stopped: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<()>>>,
}

impl Pump {
    pub fn start(router: Shared, keys: SharedKeys) -> Result<Self> {
        let (tx, rx) = mpsc::sync_channel(1);
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = stopped.clone();
        let worker = thread::Builder::new()
            .name("omni-keyboard".into())
            .spawn(move || {
                CONTEXT.with(|slot| {
                    let context = slot.get_or_init(|| Context {
                        router,
                        keys,
                        last_event: Cell::new(None),
                        fault: Cell::new(false),
                        away: Cell::new(false),
                    });
                    run(context, tx, &stop)
                })
            })?;
        let Ok(id) = rx.recv() else {
            worker
                .join()
                .map_err(|_| anyhow::anyhow!(tr!(windows_loop)))??;
            anyhow::bail!(tr!(windows_hooks));
        };
        Ok(Self {
            id,
            epoch: 0,
            stopped,
            worker: Some(worker),
        })
    }

    pub fn update(&mut self, epoch: u64) -> Result<()> {
        if self.worker.as_ref().is_some_and(|w| w.is_finished()) {
            self.worker
                .take()
                .unwrap()
                .join()
                .map_err(|_| anyhow::anyhow!(tr!(windows_loop)))??;
            anyhow::bail!(tr!(windows_loop));
        }
        if epoch != self.epoch {
            // SAFETY: the handshake guarantees a queue. There is no payload.
            ensure!(
                unsafe { PostThreadMessageW(self.id, RECHECK, 0, 0) } != 0,
                tr!(windows_loop)
            );
            self.epoch = epoch;
        }
        Ok(())
    }
}

impl Drop for Pump {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            // SAFETY: wake only our own pump. If its queue is full it will
            // check the stop flag when it retrieves the next message.
            if !worker.is_finished() {
                unsafe { PostThreadMessageW(self.id, RECHECK, 0, 0) };
            }
            let _ = worker.join();
        }
    }
}

fn run(ctx: &Context, ready: mpsc::SyncSender<u32>, stop: &AtomicBool) -> Result<()> {
    let mut msg = MSG::default();
    // SAFETY: a writable MSG and PM_NOREMOVE create the thread queue.
    unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE) };
    let mut listener = Listener::new()?;
    // SAFETY: the worker stays alive until stop is set or an error occurs.
    ready.send(unsafe { GetCurrentThreadId() })?;
    while !stop.load(Ordering::Acquire) {
        // SAFETY: receives only messages for this thread. WM_INPUT is
        // dispatched normally so Windows can release its backing storage.
        ensure!(
            unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0,
            tr!(windows_loop)
        );
        let mismatch = listener
            .monitor
            .as_ref()
            .is_some_and(|watch| watch.missed(&msg, ctx.last_event.get()));
        if !msg.hwnd.is_null() {
            // SAFETY: message retrieved on the owning window thread.
            unsafe { DispatchMessageW(&msg) };
        }
        if msg.message != RECHECK && !mismatch && !ctx.fault.get() {
            continue;
        }
        listener.check(ctx, mismatch)?;
    }
    Ok(())
}

struct Listener {
    hook: Hook,
    monitor: Option<monitor::Watch>,
    epoch: u64,
}

impl Listener {
    fn new() -> Result<Self> {
        Ok(Self {
            hook: Hook::install()?,
            monitor: None,
            epoch: 0,
        })
    }

    fn check(&mut self, ctx: &Context, mismatch: bool) -> Result<()> {
        let (next, remote) = {
            let r = ctx.router.lock();
            (r.keyboard_epoch(), r.focus.keyboard != LOCAL)
        };
        let changed = next != self.epoch;
        let fault = ctx.fault.replace(false);
        if (remote && (changed || mismatch)) || fault {
            let stale = self.hook.renew()?;
            if fault || (stale && (mismatch || ctx.away.get())) {
                let mut r = ctx.router.lock();
                r.capture_interrupted(ctx.keys.lock().held());
                self.epoch = r.keyboard_epoch();
                ctx.away.set(false);
                self.monitor = None;
                return Ok(());
            }
        }
        self.epoch = next;
        ctx.away.set(remote);
        if !remote {
            self.monitor = None;
        } else if changed && self.monitor.is_none() {
            self.monitor = monitor::Watch::start();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
