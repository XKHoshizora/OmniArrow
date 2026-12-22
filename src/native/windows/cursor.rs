//! While routing to a peer the hook consumes physical motion. Park the
//! stationary Windows pointer over our own small, non-activating client area.
//! This keeps the foreground keyboard target and the user's cursor scheme.
use super::*;
use std::sync::OnceLock;
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use windows_sys::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("OmniArrow.CursorParking");

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: usize, l: isize) -> isize {
    // SAFETY: the system supplies the window and all message parameters.
    unsafe {
        match msg {
            WM_SETCURSOR if l as u16 == HTCLIENT as u16 => {
                SetCursor(null_mut());
                1
            }
            WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }
}

pub(super) struct Parking {
    hwnd: HWND,
}

// Leave room for a relative movement on either side of the hotspot. Keep
// the anchor by the crossing instead of jumping across the desktop to its
// center. A queued sample from the old position must not become a screen-
// sized delta when we start forwarding input.
fn inset(value: i32, low: i32, high: i32) -> i32 {
    let gap = ((high - low) / 4).min(96);
    value.clamp(low + gap, high - 1 - gap)
}

fn anchor() -> Option<POINT> {
    let mut p = POINT::default();
    let mut clip = windows_sys::Win32::Foundation::RECT::default();
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: all buffers are stack-allocated for these synchronous calls.
    unsafe {
        if GetCursorPos(&mut p) == 0
            || GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut info) == 0
            || GetClipCursor(&mut clip) == 0
        {
            return None;
        }
    }
    let m = info.rcMonitor;
    if m.left >= m.right || m.top >= m.bottom {
        return None;
    }
    p.x = inset(p.x, m.left, m.right);
    p.y = inset(p.y, m.top, m.bottom);
    // Never change another application's cursor bounds. A successful
    // enqueue alone wouldn't tell us if Windows clipped the destination.
    ((clip.left..clip.right).contains(&p.x) && (clip.top..clip.bottom).contains(&p.y)).then_some(p)
}

impl Parking {
    pub fn new() -> Self {
        Self { hwnd: null_mut() }
    }

    pub fn park(&mut self) -> Option<POINT> {
        let p = anchor()?;
        // SAFETY: the class name and window procedure live for the process.
        // A null class cursor lets WM_SETCURSOR select the empty cursor.
        // This thread is also the sole owner of the parking window. Retry
        // temporary registration and creation failures on the next gesture.
        static REGISTERED: OnceLock<()> = OnceLock::new();
        unsafe {
            if REGISTERED.get().is_none() {
                if RegisterClassW(&WNDCLASSW {
                    lpfnWndProc: Some(window_proc),
                    hInstance: GetModuleHandleW(null()),
                    lpszClassName: CLASS,
                    ..Default::default()
                }) == 0
                {
                    return None;
                }
                let _ = REGISTERED.set(());
            }
            if self.hwnd.is_null() {
                // A layered, unpainted popup can pass hit tests through to
                // the foreground window even with nonzero constant alpha.
                // Only the physical pixel under the pointer needs to be ours.
                self.hwnd = CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                    CLASS,
                    null(),
                    WS_POPUP,
                    p.x,
                    p.y,
                    1,
                    1,
                    null_mut(),
                    null_mut(),
                    GetModuleHandleW(null()),
                    null(),
                );
            }
            (!self.hwnd.is_null()
                && SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    p.x,
                    p.y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                ) != 0)
                .then_some(p)
        }
    }

    pub fn hide(&self) {
        if !self.hwnd.is_null() {
            // SAFETY: this object owns the non-activating window.
            unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
    }
}

impl Drop for Parking {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            // SAFETY: remove our own window even on errors and shutdown.
            unsafe { DestroyWindow(self.hwnd) };
        }
    }
}

/// Explicit desktop test only. Moves the system pointer briefly, without
/// installing hooks, sending keys or clicking. Always restore on failure.
#[test]
#[ignore = "requires a visible idle Windows desktop and moves the pointer"]
fn visible_cursor_round_trip() {
    use std::time::{Duration, Instant};

    fn sample() -> (bool, POINT) {
        let mut info = CURSORINFO {
            cbSize: size_of::<CURSORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: a writable, correctly sized structure is supplied.
        assert_ne!(unsafe { GetCursorInfo(&mut info) }, 0);
        (
            info.flags & CURSOR_SHOWING != 0 && !info.hCursor.is_null(),
            info.ptScreenPos,
        )
    }
    fn pump() {
        let until = Instant::now() + Duration::from_millis(100);
        let mut msg = MSG::default();
        while Instant::now() < until {
            // SAFETY: only messages for this test thread are dispatched.
            unsafe {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    DispatchMessageW(&msg);
                }
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }
    struct Restore(POINT);
    impl Drop for Restore {
        fn drop(&mut self) {
            // SAFETY: the position came from this desktop.
            unsafe { SetCursorPos(self.0.x, self.0.y) };
        }
    }
    let mut desktop = open().unwrap();
    let (initial, at) = sample();
    assert!(initial, "start with a visible system cursor");
    let _restore = Restore(at);
    // SAFETY: only compare window handles and read screen geometry.
    let (foreground, ox, oy) = unsafe {
        (
            GetForegroundWindow(),
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
        )
    };
    for normal_return in [true, false] {
        let mut park = Parking::new();
        let p = park.park().unwrap();
        desktop.inject(Event::Move(p.x - ox, p.y - oy)).unwrap();
        pump();
        let (visible, pos) = sample();
        // SAFETY: these calls neither activate nor change other windows.
        unsafe {
            assert_eq!(GetForegroundWindow(), foreground, "keyboard focus changed");
            assert_eq!(WindowFromPoint(pos), park.hwnd, "missed the parking window");
        }
        assert!(!visible, "pointer still visible over the parking window");
        if normal_return {
            desktop.inject(Event::Move(at.x - ox, at.y - oy)).unwrap();
            park.hide();
        }
        drop(park);
        pump();
        assert!(sample().0, "pointer not restored on return or shutdown");
    }
}

#[test]
fn parking_stays_near_the_edge_on_each_monitor() {
    for (lo, hi) in [(-1920, 0), (0, 3440), (3440, 4880), (0, 64)] {
        for x in [lo, lo + 1, (lo + hi) / 2, hi - 2, hi - 1] {
            let parked = inset(x, lo, hi);
            assert!(parked > lo && parked < hi - 1);
            assert!(x.abs_diff(parked) <= 96);
        }
    }
}
