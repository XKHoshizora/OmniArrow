//! Winit keeps the resizable top-level window style and handles the working
//! area when maximized. Hand native caption hits back to Windows for Snap,
//! the system menu, dragging between monitors, double-click and Alt+F4.
use super::{BUTTON, Bar, Context};
use std::cell::RefCell;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        Input::KeyboardAndMouse::{
            GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT,
            TrackMouseEvent,
        },
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

const SUBCLASS: usize = 1;
const BUTTONS: [u32; 3] = [HTMINBUTTON, HTMAXBUTTON, HTCLOSE];
mod pointer;
pub(in crate::desktop) use pointer::canvas_cursor;

struct State {
    ctx: Context,
    layout: Option<(Bar, f32)>,
    hot: Option<usize>,
    pressed: Option<u32>,
    icons: [Option<WindowIcon>; 2],
    pointers: pointer::Pointers,
}
thread_local! {
    // The sole root window and all its messages belong to the UI thread.
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

pub(in crate::desktop) fn install(handle: isize, ctx: Context) {
    // SAFETY: the handle comes from the live root window on this UI thread.
    // No borrowed pointer is retained or passed as subclass data.
    if unsafe { SetWindowSubclass(handle as HWND, Some(procedure), SUBCLASS, 0) } != 0 {
        let pointers = pointer::Pointers::new(handle as HWND);
        STATE.set(Some(State {
            ctx,
            layout: None,
            hot: None,
            pressed: None,
            icons: [None, None],
            pointers,
        }));
        // SAFETY: the root window is attached to this thread.
        unsafe { refresh_icons(handle as HWND, GetDpiForWindow(handle as HWND)) };
    }
}

// Winit accepts a single bitmap. Use the same per-DPI resources as
// Explorer for the window switcher and taskbar, including the small dots.
struct WindowIcon(HICON);
impl Drop for WindowIcon {
    fn drop(&mut self) {
        // SAFETY: we own exactly this non-shared LoadImageW result.
        unsafe { DestroyIcon(self.0) };
    }
}

unsafe fn refresh_icons(hwnd: HWND, dpi: u32) {
    // SAFETY: hwnd is the live window on this thread. Resource group 1
    // belongs to this executable (build.rs). Keep each handle alive until
    // it is replaced or the window is destroyed. Winit owns the originals.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        if module.is_null() || dpi == 0 {
            return;
        }
        for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            let px = GetSystemMetricsForDpi(metric, dpi);
            // MAKEINTRESOURCEW(1) encodes an ordinal, never a string address.
            let handle = LoadImageW(
                module,
                std::ptr::without_provenance(1),
                IMAGE_ICON,
                px,
                px,
                0,
            );
            if !handle.is_null() {
                let icon = WindowIcon(handle);
                SendMessageW(hwnd, WM_SETICON, kind as WPARAM, icon.0 as LPARAM);
                STATE.with_borrow_mut(|state| {
                    if let Some(state) = state {
                        state.icons[kind as usize] = Some(icon);
                    }
                });
            }
        }
    }
}

pub(super) fn update(ctx: &Context, bar: Bar) -> bool {
    let scale = ctx.pixels_per_point();
    STATE.with_borrow_mut(|slot| {
        let Some(state) = slot else { return false };
        state.layout = Some((bar, scale));
        true
    })
}

pub(super) fn hovered(index: usize) -> Option<bool> {
    STATE.with_borrow(|slot| slot.as_ref().map(|state| state.hot == Some(index)))
}

fn hover(hit: u32) {
    let next = BUTTONS.iter().position(|b| *b == hit);
    let changed = STATE.with_borrow_mut(|slot| {
        let state = slot.as_mut()?;
        if next == state.hot {
            return None;
        }
        state.hot = next;
        Some(state.ctx.clone())
    });
    if let Some(ctx) = changed {
        ctx.request_repaint();
    }
}

fn hit_test(bar: Bar, w: f32, h: f32, x: f32, y: f32, zoomed: bool) -> u32 {
    if x < 0. || y < 0. || x >= w || y >= h {
        return HTNOWHERE;
    }
    if !zoomed {
        let left = x < 6.;
        let right = x >= w - 6.;
        if y < 6. {
            return if left {
                HTTOPLEFT
            } else if right {
                HTTOPRIGHT
            } else {
                HTTOP
            };
        }
        if y >= h - 6. {
            return if left {
                HTBOTTOMLEFT
            } else if right {
                HTBOTTOMRIGHT
            } else {
                HTBOTTOM
            };
        }
        if left {
            return HTLEFT;
        }
        if right {
            return HTRIGHT;
        }
    }
    if y < bar.height {
        if x >= w - BUTTON {
            return HTCLOSE;
        }
        if x >= w - 2. * BUTTON {
            return HTMAXBUTTON;
        }
        if x >= w - 3. * BUTTON {
            return HTMINBUTTON;
        }
        if x < bar.drag_end {
            return HTCAPTION;
        }
    }
    HTCLIENT
}

unsafe fn hit(hwnd: HWND, l: LPARAM, screen: bool) -> Option<u32> {
    let (bar, scale) = STATE.with_borrow(|slot| slot.as_ref().and_then(|s| s.layout))?;
    let mut pos = POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    };
    let mut r = RECT::default();
    // SAFETY: called by procedure on the same live window. Non-client
    // messages carry signed screen coordinates, captured events are local.
    unsafe {
        if (screen && ScreenToClient(hwnd, &mut pos) == 0) || GetClientRect(hwnd, &mut r) == 0 {
            return None;
        }
        Some(hit_test(
            bar,
            r.right as f32 / scale,
            r.bottom as f32 / scale,
            pos.x as f32 / scale,
            pos.y as f32 / scale,
            IsZoomed(hwnd) != 0,
        ))
    }
}

fn take_pressed() -> Option<u32> {
    STATE.with_borrow_mut(|s| s.as_mut()?.pressed.take())
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: comctl32 supplies a live HWND. All Win32 output buffers are
    // local, and no RefCell borrow is held across a call into Win32.
    unsafe {
        match msg {
            WM_SETCURSOR if w as HWND == hwnd && l as u16 == HTCLIENT as u16 => {
                if pointer::apply() {
                    return 1;
                }
            }
            pointer::REFRESH => {
                pointer::refresh(hwnd);
                return 0;
            }
            WM_SETTINGCHANGE | WM_DPICHANGED => {
                if msg == WM_DPICHANGED {
                    refresh_icons(hwnd, (w & 0xffff) as u32);
                }
                pointer::reload(hwnd);
            }
            WM_NCHITTEST => {
                if let Some(result) = hit(hwnd, l, true) {
                    return result as LRESULT;
                }
            }
            // DefWindowProc tracks clicks against its own (shorter) title
            // strip. Track the actual painted area instead, leaving hover
            // on HTMAXBUTTON to Windows for Snap Layouts.
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if BUTTONS.contains(&(w as u32)) => {
                SetCapture(hwnd);
                if GetCapture() == hwnd {
                    STATE.with_borrow_mut(|s| {
                        if let Some(state) = s {
                            state.pressed = Some(w as u32);
                        }
                    });
                    hover(w as u32);
                }
                return 0;
            }
            WM_LBUTTONUP | WM_NCLBUTTONUP => {
                if let Some(pressed) = take_pressed() {
                    let released = hit(hwnd, l, msg == WM_NCLBUTTONUP);
                    if GetCapture() == hwnd {
                        ReleaseCapture();
                    }
                    hover(HTNOWHERE);
                    if released == Some(pressed) {
                        let command = match pressed {
                            HTMINBUTTON => SC_MINIMIZE,
                            HTMAXBUTTON if IsZoomed(hwnd) != 0 => SC_RESTORE,
                            HTMAXBUTTON => SC_MAXIMIZE,
                            _ => SC_CLOSE,
                        };
                        PostMessageW(hwnd, WM_SYSCOMMAND, command as WPARAM, 0);
                    }
                    return 0;
                }
            }
            WM_CAPTURECHANGED | WM_CANCELMODE | WM_KILLFOCUS => {
                if take_pressed().is_some() && GetCapture() == hwnd {
                    ReleaseCapture();
                }
                hover(HTNOWHERE);
            }
            WM_NCMOUSEMOVE => {
                hover(w as u32);
                if BUTTONS.contains(&(w as u32)) {
                    TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_NONCLIENT | TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    });
                }
            }
            WM_MOUSEMOVE
                if STATE.with_borrow(|s| s.as_ref().is_some_and(|v| v.pressed.is_some())) =>
            {
                hover(hit(hwnd, l, false).unwrap_or(HTNOWHERE));
                return 0;
            }
            WM_NCMOUSELEAVE | WM_MOUSEMOVE => hover(HTNOWHERE),
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(procedure), SUBCLASS);
                let result = DefSubclassProc(hwnd, msg, w, l);
                STATE.set(None);
                return result;
            }
            _ => {}
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_native_hit_regions_match_caption_controls() {
        let bar = Bar {
            drag_end: 380.,
            height: 60.,
        };
        let hit = |x, y| hit_test(bar, 840., 568., x, y, false);
        assert_eq!(hit(65., 34.), HTCAPTION);
        assert_eq!(hit(343., 34.), HTCAPTION);
        for x in [390., 541., 648., 691.] {
            assert_eq!(hit(x, 34.), HTCLIENT);
        }
        for (i, expected) in BUTTONS.iter().enumerate() {
            assert_eq!(hit(840. - (2.5 - i as f32) * BUTTON, 30.), *expected);
        }
        assert_eq!(hit(792., 1.), HTTOP);
        assert_eq!(hit(1., 566.), HTBOTTOMLEFT);
        assert_eq!(hit(839., 1.), HTTOPRIGHT);
        assert_eq!(hit_test(bar, 840., 568., 839., 1., true), HTCLOSE);
        assert_eq!(hit(227., 64.), HTCLIENT);
        assert_eq!(hit_test(bar, 840., 568., 841., 5., true), HTNOWHERE);
        assert_eq!(hit_test(bar, 840., 568., 835., -1., true), HTNOWHERE);
    }
}
