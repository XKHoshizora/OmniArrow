//! Win32 low-level hooks are delivered on the installing thread. The only
//! shared state touched from a callback is the in-memory focus router.
use super::{Desktop, Event, Shared};
use crate::router::LOCAL;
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
    Foundation::{HWND, POINT},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
        Input::KeyboardAndMouse::*,
        WindowsAndMessaging::*,
    },
};

pub const OS: &str = "Windows";
mod cursor;
mod keys;
#[derive(Clone, Copy)]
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
    keys: keys::Keys,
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
    fn motion(&mut self, p: POINT, prev: POINT) -> bool {
        let mut r = self.r.lock();
        if r.return_pending() {
            // The return point has been chosen but not yet applied. Do not
            // expose the parking pixel or react to stale absolute positions.
            return true;
        }
        let remote = r.focus.mouse != LOCAL;
        let (x, y) = (p.x - self.d.x, p.y - self.d.y);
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
            self.keys.before_handoff(&mut r);
        }
        let block = r.motion(x, y, dx, dy);
        self.last_local = (!remote && !block).then_some((x, y));
        let changed = remote != (r.focus.mouse != LOCAL);
        drop(r);
        if changed {
            // SAFETY: null HWND posts to this hook thread's message queue.
            // No pointers are passed. Do not wait for the next timer tick.
            unsafe { PostMessageW(null_mut(), WM_FOCUS_CHANGED, 0, 0) };
        }
        block
    }
}
thread_local! {static CURRENT:RefCell<Option<Capture>>=const{RefCell::new(None)};}

pub fn open() -> Result<Box<dyn Desktop>> {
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
        Ok(Box::new(d))
    }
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

unsafe extern "system" fn key_hook(n: i32, w: usize, l: isize) -> isize {
    if n == 0 && l != 0 {
        // SAFETY: HC_ACTION on WH_KEYBOARD_LL guarantees this payload for this call.
        let data = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        if data.flags & LLKHF_INJECTED == 0 {
            let block = CURRENT.with(|slot| {
                let Ok(mut s) = slot.try_borrow_mut() else {
                    return false;
                };
                let Some(c) = s.as_mut() else { return false };
                c.keys.input(&mut c.r.lock(), data)
            });
            if block {
                return 1;
            }
        }
    }
    // SAFETY: forward the original hook arguments without retaining the pointer.
    unsafe { CallNextHookEx(null_mut(), n, w, l) }
}
unsafe extern "system" fn mouse_hook(n: i32, w: usize, l: isize) -> isize {
    if n == 0 && l != 0 {
        // SAFETY: HC_ACTION on WH_MOUSE_LL guarantees a live MSLLHOOKSTRUCT.
        let data = unsafe { &*(l as *const MSLLHOOKSTRUCT) };
        if data.flags & LLMHF_INJECTED == 0
            && CURRENT.with(|slot| {
                let Ok(mut s) = slot.try_borrow_mut() else {
                    return false;
                };
                let Some(c) = s.as_mut() else { return false };
                let msg = w as u32;
                match msg {
                    WM_MOUSEMOVE => {
                        let mut prev = POINT::default();
                        // SAFETY: prev is writable for the duration of this call.
                        if unsafe { GetCursorPos(&mut prev) } == 0 {
                            return false;
                        }
                        c.motion(data.pt, prev)
                    }
                    WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP
                    | WM_MBUTTONDOWN | WM_MBUTTONUP => {
                        let b = match msg {
                            WM_LBUTTONDOWN | WM_LBUTTONUP => 1,
                            WM_MBUTTONDOWN | WM_MBUTTONUP => 2,
                            _ => 3,
                        };
                        let mut r = c.r.lock();
                        if msg == WM_LBUTTONDOWN && r.focus.mouse != r.focus.keyboard {
                            c.keys.before_handoff(&mut r);
                        }
                        r.input(Event::Button(
                            b,
                            matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN),
                        ))
                    }
                    WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                        let mut r = c.r.lock();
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
            })
        {
            return 1;
        }
    }
    // SAFETY: forward the original arguments.
    unsafe { CallNextHookEx(null_mut(), n, w, l) }
}

struct Hooks {
    mouse: HHOOK,
    key: HHOOK,
    timer: usize,
}
impl Drop for Hooks {
    fn drop(&mut self) {
        // SAFETY: these handles are owned by the current input loop.
        unsafe {
            if self.timer != 0 {
                KillTimer(null_mut(), self.timer);
            }
            if !self.mouse.is_null() {
                UnhookWindowsHookEx(self.mouse);
            }
            if !self.key.is_null() {
                UnhookWindowsHookEx(self.key);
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

impl Desktop for Win {
    fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }
    fn capture(&mut self, r: Shared, stop: &AtomicBool, ready: &dyn Fn()) -> Result<()> {
        CURRENT.with(|slot| {
            *slot.borrow_mut() = Some(Capture {
                d: *self,
                r: r.clone(),
                wheel: (0, 0),
                last_local: None,
                keys: keys::Keys::default(),
            })
        });
        // SAFETY: callback functions live for the process lifetime. Hooks installs
        // and drops both handles on this thread, including partial setup failures.
        let hooks = unsafe {
            let module = GetModuleHandleW(null());
            Hooks {
                mouse: SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), module, 0),
                key: SetWindowsHookExW(WH_KEYBOARD_LL, Some(key_hook), module, 0),
                timer: SetTimer(null_mut(), 0, 10, None),
            }
        };
        ensure!(
            !hooks.mouse.is_null() && !hooks.key.is_null() && hooks.timer != 0,
            tr!(windows_hooks)
        );
        let mut parking = cursor::Parking::new();
        ready();
        let mut away = false;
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
            let (mouse, _, warp) = r.lock().poll();
            if let Some((x, y)) = warp {
                self.inject(Event::Move(x, y))?
            } else if mouse && !away {
                parking.show(true);
                self.inject(Event::Move(parking.x - self.x, parking.y - self.y))?
            }
            if !mouse && away {
                // Reveal only after moving the hotspot back to the seam.
                parking.show(false);
            }
            away = mouse;
        }
        Ok(())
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
