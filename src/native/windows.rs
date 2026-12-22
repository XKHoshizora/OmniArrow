//! Win32 delivers each low-level hook on its installing thread. The mouse
//! owns cursor parking. The keyboard has an independent message pump. Both
//! acquire the router first and the small Windows stroke table second.
use super::{DISPLAY_INTERVAL, Desktop, Event, Geometry, Shared};
use crate::router::{LOCAL, Router};
use anyhow::{Result, ensure};
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    sync::{
        Once,
        atomic::{AtomicBool, Ordering},
    },
};
use windows_sys::Win32::{
    Foundation::{ERROR_INVALID_HOOK_HANDLE, GetLastError, HWND, POINT},
    Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};

pub const OS: &str = "Windows";
mod compatibility;
mod cursor;
pub(crate) use compatibility::{input_component, running_elevated};
mod input_desktop;
mod keyboard;
mod keys;
mod recovery;
#[derive(Clone, Copy, PartialEq, Eq)]
struct Win {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}
struct Capture {
    d: Win,
    r: Shared,
    wheel: (i32, i32),
    last_local: Option<(i32, i32)>,
    edge: recovery::Edge,
    observed: bool,
    interrupted: bool,
    keys: keyboard::SharedKeys,
}
const WM_FOCUS_CHANGED: u32 = WM_APP + 37;

// Some drivers report a clipped hotspot at the outermost pixel. Recover
// direction from the preceding local sample when the OS cursor already
// matches the new coordinate. Never subtract across two different screens.
fn edge_delta(next: i32, current: i32, previous: i32, length: i32) -> i32 {
    let delta = next - current;
    if delta == 0 && (next == 0 || next == length - 1) {
        next - previous
    } else {
        delta
    }
}

impl Capture {
    fn interrupt(&mut self) -> bool {
        self.interrupted = true;
        // SAFETY: signal our own pump. Do not wait for the router in a hook.
        unsafe {
            PostMessageW(null_mut(), WM_FOCUS_CHANGED, 0, 0);
        }
        false
    }

    fn motion(&mut self, r: &mut Router, p: POINT, prev: POINT) -> bool {
        if r.return_pending() || r.entry_pending() {
            // The return point has been chosen but not yet applied. Do not
            // expose the parking pixel or react to stale absolute positions.
            return true;
        }
        let remote = r.focus.mouse != LOCAL;
        let (x, y) = (p.x - self.d.x, p.y - self.d.y);
        if !remote && self.edge.blocked(x, y, self.d.w, self.d.h) {
            self.last_local = Some((x, y));
            return false;
        }
        let (px, py) = (prev.x - self.d.x, prev.y - self.d.y);
        let (dx, dy) = if remote {
            (x - px, y - py)
        } else {
            let (lx, ly) = self.last_local.unwrap_or((px, py));
            (
                edge_delta(x, px, lx, self.d.w),
                edge_delta(y, py, ly, self.d.h),
            )
        };
        if !remote && (x <= 0 || x >= self.d.w - 1 || y <= 0 || y >= self.d.h - 1) {
            // A real drag can outlive an explicit reclaim. A positive
            // sample blocks handoff, a zero never ends an active contact.
            // SAFETY: these queries have no pointer arguments.
            if [VK_LBUTTON, VK_MBUTTON, VK_RBUTTON]
                .into_iter()
                .any(|button| unsafe { GetAsyncKeyState(i32::from(button)) } < 0)
            {
                self.last_local = Some((x, y));
                return false;
            }
            self.keys.lock().before_handoff(r);
        }
        let block = r.motion(x, y, dx, dy);
        self.last_local = (!remote && !block).then_some((x, y));
        let changed = r.entry_pending() || remote != (r.focus.mouse != LOCAL);
        if changed {
            // SAFETY: null HWND posts to this hook thread's message queue.
            // No pointers are passed. Do not wait for the next timer tick.
            unsafe { PostMessageW(null_mut(), WM_FOCUS_CHANGED, 0, 0) };
        }
        block
    }
}
thread_local! {static CURRENT:RefCell<Option<Capture>>=const{RefCell::new(None)};}

fn metrics() -> Result<Win> {
    static DPI: Once = Once::new();
    // SAFETY: constant DPI context and virtual-screen metrics, no borrowed handles.
    unsafe {
        DPI.call_once(|| {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        });
        let d = Win {
            x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            y: GetSystemMetrics(SM_YVIRTUALSCREEN),
            w: GetSystemMetrics(SM_CXVIRTUALSCREEN),
            h: GetSystemMetrics(SM_CYVIRTUALSCREEN),
        };
        ensure!(d.w > 0 && d.h > 0, tr!(no_windows));
        Ok(d)
    }
}
pub fn open() -> Result<Box<dyn Desktop>> {
    Ok(Box::new(metrics()?))
}

unsafe extern "system" fn monitor_rect(
    _: HMONITOR,
    _: HDC,
    rect: *mut windows_sys::Win32::Foundation::RECT,
    data: isize,
) -> i32 {
    if rect.is_null() {
        return 0;
    }
    // SAFETY: EnumDisplayMonitors calls synchronously with a borrowed RECT
    // and the exclusive scratch vector passed by Win::refresh.
    let (r, rects) = unsafe { (&*rect, &mut *(data as *mut Vec<crate::display::Rect>)) };
    if rects.len() >= crate::display::MAX_DISPLAYS {
        return 0;
    }
    rects.push([
        r.left,
        r.top,
        r.right.saturating_sub(r.left),
        r.bottom.saturating_sub(r.top),
    ]);
    1
}

// Set 1 scan code -> evdev. Extended navigation keys differ from the keypad.
const EXTENDED: &[(u16, u16)] = &[
    (0x1c, 96),
    (0x1d, 97),
    (0x35, 98),
    (0x37, 99),
    (0x38, 100),
    (0x47, 102),
    (0x48, 103),
    (0x49, 104),
    (0x4b, 105),
    (0x4d, 106),
    (0x4f, 107),
    (0x50, 108),
    (0x51, 109),
    (0x52, 110),
    (0x53, 111),
    (0x5b, 125),
    (0x5c, 126),
    (0x5d, 127),
];

fn physical_key(data: &KBDLLHOOKSTRUCT) -> Option<u16> {
    if data.flags & LLKHF_INJECTED != 0 || data.vkCode == u32::from(VK_PACKET) {
        return None;
    }
    if data.vkCode == u32::from(VK_PAUSE) {
        return Some(119);
    }
    fn translate(scan: u32, extended: bool) -> Option<u16> {
        let key = match scan {
            1..=0x7f => scan as u16,
            0xe001..=0xe07f => (scan & 0xff) as u16,
            _ => return None,
        };
        if (extended || scan > 0xff) && key != 69 {
            return EXTENDED.iter().find(|(s, _)| *s == key).map(|v| v.1);
        }
        Event::valid_key(key).then_some(key)
    }
    translate(data.scanCode, data.flags & LLKHF_EXTENDED != 0).or_else(|| {
        // Some keyboard drivers report a virtual key with no usable scan
        // code. Use the system's physical mapping, never a character/IME
        // conversion. Preserve E0 so navigation cannot become a keypad key.
        // SAFETY: MapVirtualKeyW takes integers and borrows no memory.
        let mapped = unsafe { MapVirtualKeyW(data.vkCode, MAPVK_VK_TO_VSC_EX) };
        translate(mapped, data.flags & LLKHF_EXTENDED != 0)
    })
}

unsafe extern "system" fn mouse_hook(n: i32, w: usize, l: isize) -> isize {
    if n == 0 && l != 0 {
        // SAFETY: HC_ACTION on WH_MOUSE_LL guarantees a live MSLLHOOKSTRUCT.
        let data = unsafe { &*(l as *const MSLLHOOKSTRUCT) };
        if CURRENT.with(|slot| {
            let Ok(mut s) = slot.try_borrow_mut() else {
                return false;
            };
            let Some(c) = s.as_mut() else { return false };
            let msg = w as u32;
            c.observed |= msg == WM_MOUSEMOVE;
            if data.flags & LLMHF_INJECTED != 0 || c.interrupted {
                return false;
            }
            // Like the keyboard hook, do not wait indefinitely: Windows
            // may silently remove an unresponsive low-level hook.
            let router = c.r.clone();
            let Some(mut r) = router.try_lock_for(std::time::Duration::from_millis(8)) else {
                return c.interrupt();
            };
            match msg {
                WM_MOUSEMOVE => {
                    let mut prev = POINT::default();
                    // SAFETY: prev is writable for the duration of this call.
                    if unsafe { GetCursorPos(&mut prev) } == 0 {
                        return c.interrupt();
                    }
                    c.motion(&mut r, data.pt, prev)
                }
                WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONDOWN
                | WM_MBUTTONUP => {
                    let b = match msg {
                        WM_LBUTTONDOWN | WM_LBUTTONUP => 1,
                        WM_MBUTTONDOWN | WM_MBUTTONUP => 2,
                        _ => 3,
                    };
                    if msg == WM_LBUTTONDOWN && r.focus.mouse != r.focus.keyboard {
                        c.keys.lock().before_handoff(&mut r);
                    }
                    r.input(Event::Button(
                        b,
                        matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN),
                    ))
                }
                WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                    if r.focus.mouse == LOCAL {
                        return false;
                    }
                    let delta = (data.mouseData >> 16) as i16 as i32;
                    if msg == WM_MOUSEWHEEL {
                        c.wheel.1 += delta
                    } else {
                        c.wheel.0 += delta
                    }
                    let (x, y) = (c.wheel.0 / 120, c.wheel.1 / 120);
                    c.wheel.0 %= 120;
                    c.wheel.1 %= 120;
                    if (x, y) != (0, 0) {
                        r.input(Event::Wheel(x.clamp(-32, 32), y.clamp(-32, 32)));
                    }
                    true
                }
                _ => false,
            }
        }) {
            return 1;
        }
    }
    // SAFETY: forward the original arguments.
    unsafe { CallNextHookEx(null_mut(), n, w, l) }
}

struct Hook(HHOOK, WINDOWS_HOOK_ID, HOOKPROC);

impl Hook {
    fn install(kind: WINDOWS_HOOK_ID, callback: HOOKPROC) -> Result<Self> {
        // SAFETY: these are our own process-lifetime low-level callbacks.
        let h = unsafe { SetWindowsHookExW(kind, callback, GetModuleHandleW(null()), 0) };
        ensure!(!h.is_null(), tr!(windows_hooks));
        Ok(Self(h, kind, callback))
    }

    // Renew on the owning thread. A timing mismatch is only a reason to
    // check. Only an invalid previous handle establishes an actual gap.
    fn renew(&mut self) -> Result<bool> {
        let next = Self::install(self.1, self.2)?;
        // SAFETY: the previous handle is ours. Read the error immediately.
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

struct Hooks {
    mouse: Hook,
    timer: usize,
}
impl Drop for Hooks {
    fn drop(&mut self) {
        // SAFETY: these handles are owned by the current input loop.
        unsafe {
            if self.timer != 0 {
                KillTimer(null_mut(), self.timer);
            }
        }
        CURRENT.with(|slot| *slot.borrow_mut() = None)
    }
}

fn emit(event: INPUT) -> Result<()> {
    // SAFETY: SendInput consumes a single initialized Win32 INPUT synchronously.
    ensure!(
        unsafe { SendInput(1, &event, size_of::<INPUT>() as i32) } == 1,
        tr!(permission_windows)
    );
    Ok(())
}
fn mouse(flags: u32, data: i32, x: i32, y: i32) -> Result<()> {
    emit(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                mouseData: data as u32,
                dx: x,
                dy: y,
                ..Default::default()
            },
        },
    })
}

impl Win {
    fn pump(
        &mut self,
        r: &Shared,
        keys: &keyboard::SharedKeys,
        stop: &AtomicBool,
        ready: &dyn Fn(),
    ) -> Result<()> {
        let mut keyboard = keyboard::Pump::start(r.clone(), keys.clone())?;
        let mut hooks = Hooks {
            mouse: Hook::install(WH_MOUSE_LL, Some(mouse_hook))?,
            // SAFETY: a thread-owned timer without a callback.
            timer: unsafe { SetTimer(null_mut(), 0, 10, None) },
        };
        ensure!(hooks.timer != 0, tr!(windows_hooks));
        CURRENT.with(|slot| {
            *slot.borrow_mut() = Some(Capture {
                d: *self,
                r: r.clone(),
                wheel: (0, 0),
                last_local: None,
                edge: recovery::Edge::default(),
                observed: false,
                interrupted: false,
                keys: keys.clone(),
            })
        });
        let mut parking = cursor::Parking::new();
        let mut watch = recovery::MotionWatch::default();
        let mut desktop = input_desktop::Access::attach(r, keys);
        ready();
        let mut away = false;
        let mut next_display = std::time::Instant::now();
        let mut msg = MSG::default();
        while !stop.load(Ordering::Acquire) {
            // SAFETY: timer messages wake this dedicated thread to apply UI changes.
            ensure!(
                unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0,
                tr!(windows_loop)
            );
            if !msg.hwnd.is_null() {
                // SAFETY: dispatch only messages retrieved on this thread.
                unsafe { DispatchMessageW(&msg) };
            }
            if compatibility::switch_pending(r) {
                // Drop both installed hooks on their owning threads before
                // the other process can become the input owner.
                return Ok(());
            }
            if !desktop.active(r, keys) {
                // Never warp the pointer onto a lock screen or secure prompt.
                let epoch = r.lock().keyboard_epoch();
                keyboard.update(epoch)?;
                if away {
                    parking.hide();
                    away = false;
                }
                watch.reset();
                continue;
            }
            if std::time::Instant::now() >= next_display {
                next_display = std::time::Instant::now() + DISPLAY_INTERVAL;
                let previous = *self;
                if let Ok(map) = self.refresh() {
                    let mut router = r.lock();
                    if previous != *self || &map != router.geometry() {
                        router.set_local_geometry(map);
                        drop(router);
                        CURRENT.with(|slot| {
                            if let Some(c) = slot.borrow_mut().as_mut() {
                                c.d = *self;
                                c.last_local = None;
                                c.edge = recovery::Edge::default();
                            }
                        });
                    }
                }
            }
            if watch.interrupted(&mut hooks.mouse)? {
                r.lock()
                    .capture_failed(crate::router::Recovery::MouseGap, keys.lock().held());
                watch.reset();
                parking.hide();
                away = false;
                continue;
            }
            let (mouse, epoch, warp, entry) = {
                let mut router = r.lock();
                let (mouse, _, warp) = router.poll();
                (mouse, router.keyboard_epoch(), warp, router.entry_ticket())
            };
            keyboard.update(epoch)?;
            if entry.is_some() || warp.is_some() {
                // Never hold a router lock while calling window APIs. Recheck
                // the input desktop here, independently of the idle timer.
                if !input_desktop::receiving_input() {
                    desktop.observe(false, r, keys);
                    parking.hide();
                    away = false;
                    continue;
                }
                let destination =
                    warp.or_else(|| parking.park().map(|p| (p.x - self.x, p.y - self.y)));
                let placed = destination.is_some_and(|(x, y)| {
                    (0..self.w).contains(&x)
                        && (0..self.h).contains(&y)
                        && self.inject(Event::Move(x, y)).is_ok()
                });
                away = recovery::placement(r, keys, entry.filter(|_| warp.is_none()), placed);
                if !away {
                    parking.hide();
                }
            } else if !mouse && away {
                parking.hide();
                away = false;
            }
        }
        Ok(())
    }
}

impl Desktop for Win {
    fn origin(&self) -> (i32, i32) {
        (self.x, self.y)
    }
    fn refresh(&mut self) -> Result<Geometry> {
        let current = metrics()?;
        let mut rects: Vec<crate::display::Rect> = Vec::new();
        // SAFETY: the callback and vector live for the entire enumeration.
        let ok = unsafe {
            EnumDisplayMonitors(
                null_mut(),
                null(),
                Some(monitor_rect),
                (&raw mut rects) as isize,
            )
        };
        ensure!(ok != 0, tr!(no_windows));
        let (origin, map) = Geometry::native(rects)?;
        // Never mix two snapshots across a display mode switch. SendInput
        // normalises absolute coordinates against these exact OS metrics.
        ensure!(
            origin == (current.x, current.y) && map.size() == (current.w, current.h),
            tr!(display_size)
        );
        *self = current;
        Ok(map)
    }
    fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }
    fn capture(&mut self, r: Shared, stop: &AtomicBool, ready: &dyn Fn()) -> Result<()> {
        let keys = keyboard::SharedKeys::default();
        recovery::supervise(&r, &keys, stop, ready, |online| {
            loop {
                self.pump(&r, &keys, stop, online)?;
                if stop.load(Ordering::Acquire) {
                    return Ok(());
                }
                compatibility::serve(&r, stop);
                *keys.lock() = keys::Keys::default();
            }
        })
    }
    fn inject(&mut self, e: Event) -> Result<()> {
        match e {
            Event::Move(x, y) => mouse(
                MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK | MOUSEEVENTF_MOVE,
                0,
                (x * 65536 + 32768) / self.w,
                (y * 65536 + 32768) / self.h,
            )?,
            Event::Button(code, down) => {
                let flags = match (code, down) {
                    (1, true) => MOUSEEVENTF_LEFTDOWN,
                    (1, false) => MOUSEEVENTF_LEFTUP,
                    (2, true) => MOUSEEVENTF_MIDDLEDOWN,
                    (2, false) => MOUSEEVENTF_MIDDLEUP,
                    (3, true) => MOUSEEVENTF_RIGHTDOWN,
                    _ => MOUSEEVENTF_RIGHTUP,
                };
                mouse(flags, 0, 0, 0)?
            }
            Event::Wheel(x, y) => {
                if y != 0 {
                    mouse(MOUSEEVENTF_WHEEL, y * 120, 0, 0)?
                }
                if x != 0 {
                    mouse(MOUSEEVENTF_HWHEEL, x * 120, 0, 0)?
                }
            }
            Event::Key(code, down) => {
                let mut flags = KEYEVENTF_SCANCODE;
                let mut scan = code;
                let mut vk = 0;
                if let Some((s, _)) = EXTENDED.iter().find(|(_, ev)| *ev == code) {
                    scan = *s;
                    flags |= KEYEVENTF_EXTENDEDKEY
                }
                if code == 119 {
                    vk = VK_PAUSE;
                    scan = 0;
                    flags = 0
                }
                if !down {
                    flags |= KEYEVENTF_KEYUP
                }
                emit(INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            wScan: scan,
                            dwFlags: flags,
                            ..Default::default()
                        },
                    },
                })?
            }
            _ => {}
        }
        Ok(())
    }
}

#[test]
fn hardware_mapping_accepts_missing_and_prefixed_scans_without_accepting_injected_events() {
    let map = |vk, scan, flags| {
        physical_key(&KBDLLHOOKSTRUCT {
            vkCode: u32::from(vk),
            scanCode: scan,
            flags,
            ..Default::default()
        })
    };
    assert_eq!(map(VK_A, 30, 0), Some(30));
    assert!(map(VK_A, 0, 0).is_some());
    assert_eq!(map(VK_SPACE, 0, 0), Some(57));
    assert_eq!(map(VK_SPACE, 0, LLKHF_UP), Some(57));
    assert_eq!(map(VK_LEFT, 0xe04b, 0), Some(105));
    assert_eq!(map(VK_LEFT, 0, LLKHF_EXTENDED), Some(105));
    assert_eq!(map(VK_RETURN, 0, LLKHF_EXTENDED), Some(96));
    assert_eq!(map(VK_RETURN, 0, 0), Some(28));
    assert_eq!(map(VK_LCONTROL, 0x1d, 0), Some(29));
    assert_eq!(map(VK_RCONTROL, 0x1d, LLKHF_EXTENDED), Some(97));
    assert_eq!(map(VK_PACKET, 30, 0), None);
    assert_eq!(map(VK_A, 30, LLKHF_INJECTED), None);
}

#[test]
fn clipped_edge_retains_fast_motion_without_carrying_a_stale_delta() {
    assert_eq!(edge_delta(3439, 3439, 3333, 3440), 106);
    assert_eq!(edge_delta(0, 0, 94, 3440), -94);
    assert_eq!(edge_delta(3439, 3439, 3439, 3440), 0);
    assert_eq!(edge_delta(2400, 2400, 120, 3440), 0);
    assert_eq!(edge_delta(200, 204, 170, 3440), -4);
}

#[test]
fn hook_lifecycle() {
    use crate::router::{Device, Router};
    use parking_lot::Mutex;
    use std::sync::Arc;
    let mut desk = open().unwrap();
    let stop = AtomicBool::new(false);
    let router = Arc::new(Mutex::new(Router::new(Device::default())));
    desk.capture(router, &stop, &|| stop.store(true, Ordering::Release))
        .unwrap();
    assert!(CURRENT.with(|c| c.borrow().is_none()));
}
