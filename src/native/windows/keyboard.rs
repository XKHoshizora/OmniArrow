//! The hook thread does no pointer work, I/O or UI updates. A focus change
//! renews the hook before a stale listener can spoil the next handoff.
//! Raw input is an independent liveness signal, never a second input path.
use super::*;
use parking_lot::Mutex;
use std::{
    cell::{Cell, OnceCell},
    sync::{Arc, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{ERROR_INVALID_HOOK_HANDLE, GetLastError},
    System::Threading::GetCurrentThreadId,
};

mod monitor;
pub(super) type SharedKeys = Arc<Mutex<keys::Keys>>;
const RECHECK: u32 = WM_APP + 38;
const HOLD_BEGIN: u32 = WM_APP + 39;

struct Context {
    router: Shared,
    keys: SharedKeys,
    last_event: Cell<Option<u32>>,
    fault: Cell<bool>,
    away: Cell<bool>,
}

thread_local! { static CONTEXT: OnceCell<Context> = const { OnceCell::new() }; }

impl Context {
    #[cfg(test)]
    fn handle(&self, data: &KBDLLHOOKSTRUCT) -> bool {
        self.handle_at(data, data.time)
    }

    fn handle_at(&self, data: &KBDLLHOOKSTRUCT, now: u32) -> bool {
        if data.flags & LLKHF_INJECTED != 0 {
            return false;
        }
        self.last_event.set(Some(data.time));
        if !self.fault.get()
            && let Some(mut router) = self.router.try_lock_for(Duration::from_millis(8))
        {
            self.away.set(router.focus.keyboard != LOCAL);
            // Both callbacks take this lock only inside the router lock.
            let mut keys = self.keys.lock();
            // Late hook callbacks can arrive in a burst after a scheduler
            // stall. Never type those downs into a new window. Preserve ups,
            // emergency reclaim and a physical chord that belongs to Windows.
            if self.away.get()
                && data.flags & LLKHF_UP == 0
                && data.vkCode != u32::from(VK_F12)
                && data.time != 0
                && now.wrapping_sub(data.time) as i32 >= 250
            {
                let block = keys.interrupted(data);
                router.capture_delayed(keys.held());
                return block;
            }
            let first =
                self.away.get() && data.flags & LLKHF_UP == 0 && !router.holding_remote_key();
            let blocked = keys.input(&mut router, data);
            if first && router.holding_remote_key() {
                // SAFETY: one scalar notification per hold, no key data.
                unsafe {
                    PostMessageW(null_mut(), HOLD_BEGIN, 0, 0);
                }
            }
            return blocked;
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
        // SAFETY: same millisecond uptime clock as the message timestamp.
        let now = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount() };
        if CONTEXT.with(|slot| slot.get().is_some_and(|ctx| ctx.handle_at(data, now))) {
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
        if listener.heartbeat(ctx, &msg)? {
            continue;
        }
        if msg.message != RECHECK && !mismatch && !ctx.fault.get() {
            continue;
        }
        listener.check(ctx, mismatch)?;
    }
    Ok(())
}

// WM_TIMER executes on the same message loop as the keyboard callback. A
// healthy cursor thread must never impersonate a stalled keyboard thread.
struct Heartbeat(usize);

impl Heartbeat {
    fn start() -> Result<Self> {
        // SAFETY: thread timer, system-assigned id, no callback or payload.
        let timer = unsafe { SetTimer(null_mut(), 0, 50, None) };
        ensure!(timer != 0, tr!(windows_loop));
        Ok(Self(timer))
    }
}

impl Drop for Heartbeat {
    fn drop(&mut self) {
        // SAFETY: this object owns a timer on this same message loop.
        unsafe {
            KillTimer(null_mut(), self.0);
        }
    }
}

struct Listener {
    hook: Hook,
    monitor: Option<monitor::Watch>,
    timer: Option<Heartbeat>,
    timing: Option<keys::RepeatTiming>,
    epoch: u64,
}

impl Listener {
    fn heartbeat(&mut self, ctx: &Context, msg: &MSG) -> Result<bool> {
        if !msg.hwnd.is_null() {
            return Ok(false);
        }
        if msg.message == HOLD_BEGIN {
            if self.timer.is_none() {
                self.timer = Some(Heartbeat::start()?);
            }
            return Ok(true);
        }
        if msg.message == WM_TIMER
            && self
                .timer
                .as_ref()
                .is_some_and(|timer| msg.wParam == timer.0)
        {
            self.tick(ctx)?;
            return Ok(true);
        }
        Ok(false)
    }

    fn new() -> Result<Self> {
        Ok(Self {
            hook: Hook::install()?,
            monitor: None,
            timer: None,
            timing: None,
            epoch: 0,
        })
    }

    fn tick(&mut self, ctx: &Context) -> Result<()> {
        if ctx.fault.get() {
            return self.check(ctx, false);
        }
        let expired = {
            let Some(mut r) = ctx.router.try_lock() else {
                return Ok(());
            };
            if !r.holding_remote_key() {
                self.timer = None;
                return Ok(());
            }
            let expired = self
                .timing
                .as_ref()
                .is_some_and(|t| ctx.keys.lock().expire(&mut r, Instant::now(), t));
            r.keyboard_tick();
            if !r.holding_remote_key() {
                self.timer = None;
            }
            expired
        };
        if expired {
            self.check(ctx, true)?;
        }
        Ok(())
    }

    fn rest(&mut self) {
        self.timer = None;
        self.timing = None;
        self.monitor = None;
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
            if fault
                || (stale
                    && (mismatch || (ctx.away.get() && ctx.keys.lock().held().next().is_some())))
            {
                let mut r = ctx.router.lock();
                r.capture_interrupted(ctx.keys.lock().held());
                self.epoch = r.keyboard_epoch();
                ctx.away.set(false);
                drop(r);
                self.rest();
                return Ok(());
            }
        }
        self.epoch = next;
        ctx.away.set(remote);
        if !remote {
            self.rest();
        } else if changed {
            self.timing = keys::RepeatTiming::system();
            if self.monitor.as_ref().is_none_or(|m| !m.is_registered()) {
                self.monitor = monitor::Watch::start();
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
