//! Windows owns pointer motion. Only change the cursor for this window's
//! canvas. Other windows and the system cursor scheme are untouched.
use super::*;
use eframe::egui::CursorIcon;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};

pub(super) const REFRESH: u32 = WM_APP + 55;

struct Pointer(HCURSOR);
impl Pointer {
    fn load(id: usize, size: i32) -> Option<Self> {
        // SAFETY: numeric group IDs in build.rs, loaded from this process.
        // Without LR_SHARED this module owns each resulting cursor.
        let handle = unsafe {
            let module = GetModuleHandleW(std::ptr::null());
            if module.is_null() {
                return None;
            }
            LoadImageW(
                module,
                std::ptr::without_provenance(id),
                IMAGE_CURSOR,
                size,
                size,
                0,
            )
        };
        (!handle.is_null()).then(|| Self(handle))
    }
}
impl Drop for Pointer {
    fn drop(&mut self) {
        // SAFETY: detach our private handle before dropping it on DPI change.
        unsafe {
            if GetCursor() == self.0 {
                SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_ARROW));
            }
            DestroyCursor(self.0);
        }
    }
}

pub(super) struct Pointers {
    window: HWND,
    set: [Option<Pointer>; 4],
    selected: Option<usize>,
}

impl Pointers {
    pub(super) fn new(window: HWND) -> Self {
        // SAFETY: the window belongs to our UI thread. HIGHCONTRASTW is an
        // output buffer with its size initialized as required by the API.
        let mut contrast = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        let size = unsafe {
            let dpi = GetDpiForWindow(window);
            if dpi == 0
                || SystemParametersInfoW(
                    SPI_GETHIGHCONTRAST,
                    contrast.cbSize,
                    (&raw mut contrast).cast(),
                    0,
                ) == 0
                || contrast.dwFlags & HCF_HIGHCONTRASTON != 0
            {
                0
            } else {
                GetSystemMetricsForDpi(SM_CXCURSOR, dpi)
            }
        };
        Self {
            window,
            set: std::array::from_fn(|i| {
                if !(32..=128).contains(&size) {
                    return None;
                }
                Pointer::load(101 + i, size)
            }),
            selected: None,
        }
    }

    fn choose(&mut self, icon: Option<CursorIcon>) -> Option<HWND> {
        let next = match icon {
            Some(CursorIcon::Default) => Some(0),
            Some(CursorIcon::PointingHand) => Some(1),
            Some(CursorIcon::Grabbing) => Some(2),
            Some(CursorIcon::NotAllowed) => Some(3),
            _ => None,
        }
        .filter(|&index| self.set[index].is_some());
        if self.selected == next {
            return None;
        }
        self.selected = next;
        Some(self.window)
    }
}

pub(in crate::desktop) fn canvas_cursor(icon: Option<CursorIcon>) {
    let changed = STATE.with_borrow_mut(|s| s.as_mut()?.pointers.choose(icon));
    if let Some(hwnd) = changed {
        // Winit applies the semantic cursor after our frame. Refresh after
        // it, including on release or Escape with a stationary pointer.
        // SAFETY: message carries no pointers. Only the UI thread receives it.
        unsafe {
            PostMessageW(hwnd, REFRESH, 0, 0);
        }
    }
}

pub(super) fn reload(hwnd: HWND) {
    let pointers = Pointers::new(hwnd);
    let old = STATE.with_borrow_mut(|s| {
        let s = s.as_mut()?;
        Some((std::mem::replace(&mut s.pointers, pointers), s.ctx.clone()))
    });
    if let Some((_, ctx)) = old {
        ctx.request_repaint();
    }
}

pub(super) fn apply() -> bool {
    let cursor = STATE.with_borrow(|s| {
        let pointers = &s.as_ref()?.pointers;
        Some(pointers.set[pointers.selected?].as_ref()?.0)
    });
    if let Some(cursor) = cursor {
        // SAFETY: WM_SETCURSOR is for our client area and this handle is
        // owned by the window on this thread.
        unsafe {
            SetCursor(cursor);
        }
        true
    } else {
        false
    }
}

pub(super) fn refresh(hwnd: HWND) {
    let mut p = POINT::default();
    // SAFETY: verify the current physical hit before touching the cursor.
    // If the canvas was left, winit restores the current native icon.
    unsafe {
        if GetCursorPos(&mut p) == 0 || WindowFromPoint(p) != hwnd {
            return;
        }
        let pos = ((p.y as u16 as u32) << 16 | p.x as u16 as u32) as LPARAM;
        if hit(hwnd, pos, true) == Some(HTCLIENT) {
            SendMessageW(hwnd, WM_SETCURSOR, hwnd as WPARAM, HTCLIENT as LPARAM);
        }
    }
}

#[test]
#[ignore = "exercises the native subclass in a private, inactive Windows desktop"]
fn qa_canvas_cursor_window() {
    use crate::native::test_desktop::TestDesktop;
    use std::ptr::{null, null_mut};
    struct Window(HWND);
    impl Drop for Window {
        fn drop(&mut self) {
            // SAFETY: destroyed by the same test thread that created it.
            unsafe { DestroyWindow(self.0) };
        }
    }
    std::thread::spawn(|| {
        let _desktop = TestDesktop::open();
        // SAFETY: never shown, never switched to the input desktop. Send
        // only client cursor messages to our own thread's test window.
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                windows_sys::core::w!("STATIC"),
                null(),
                WS_POPUP,
                0,
                0,
                320,
                200,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            assert!(!hwnd.is_null());
            let window = Window(hwnd);
            install(hwnd as isize, Context::default());
            for _ in 0..8 {
                for (index, icon) in [
                    CursorIcon::Default,
                    CursorIcon::PointingHand,
                    CursorIcon::Grabbing,
                    CursorIcon::NotAllowed,
                ]
                .into_iter()
                .enumerate()
                {
                    canvas_cursor(Some(icon));
                    let cursor = STATE.with_borrow(|s| {
                        let p = &s.as_ref().unwrap().pointers;
                        let expected = p.set[index].as_ref().map(|c| c.0);
                        assert_eq!(p.selected, expected.map(|_| index));
                        expected
                    });
                    if let Some(cursor) = cursor {
                        assert_eq!(
                            SendMessageW(hwnd, WM_SETCURSOR, hwnd as WPARAM, HTCLIENT as LPARAM),
                            1
                        );
                        assert_eq!(GetCursor(), cursor);
                    }
                }
                canvas_cursor(Some(CursorIcon::Text));
                assert!(!apply());
                canvas_cursor(Some(CursorIcon::Default));
                canvas_cursor(None);
                assert!(!apply());
                SendMessageW(hwnd, WM_SETTINGCHANGE, 0, 0);
                assert!(!apply());
            }
            drop(window);
            assert!(STATE.with_borrow(|s| s.is_none()));
        }
    })
    .join()
    .unwrap();
}

#[test]
fn native_canvas_resources_have_the_expected_hotspots_at_each_scale() {
    use windows_sys::Win32::Graphics::Gdi::{BITMAP, DeleteObject, GetObjectW};
    for size in [32, 40, 48, 56, 64, 72, 80, 96, 112, 128] {
        for (i, (x, y)) in [(2, 2), (9, 2), (12, 12), (12, 12)].into_iter().enumerate() {
            let pointer = Pointer::load(101 + i, size).expect("embedded cursor");
            let mut info = ICONINFO::default();
            let mut bmp = BITMAP::default();
            // SAFETY: GetIconInfo returns two owned bitmap copies.
            let bytes = unsafe {
                assert_ne!(GetIconInfo(pointer.0, &mut info), 0);
                let bytes = GetObjectW(
                    info.hbmColor,
                    size_of::<BITMAP>() as i32,
                    (&raw mut bmp).cast(),
                );
                DeleteObject(info.hbmMask);
                DeleteObject(info.hbmColor);
                bytes
            };
            assert_ne!(bytes, 0);
            assert_eq!(info.fIcon, 0);
            assert_eq!((bmp.bmWidth, bmp.bmHeight), (size, size));
            let scale = |v: i32| ((size * v + 16) / 32) as u32;
            assert_eq!(
                (info.xHotspot, info.yHotspot),
                (scale(x), scale(y)),
                "cursor {i} size {size}"
            );
        }
    }
}
