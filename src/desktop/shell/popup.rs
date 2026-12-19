//! A native, keyboard-navigable Windows menu with the same palette and
//! icon atlas as the window. Created on the tray worker, never the input hook.
use super::super::paint::{Glyph, Palette, tint};
use eframe::egui::Color32;
use std::{
    mem::size_of,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, AtomicIsize, Ordering},
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::*,
        UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_SELECTED, ODT_MENU},
            HiDpi::GetDpiForWindow,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

#[derive(Default)]
pub(super) struct Popup {
    owner: AtomicIsize,
    closed: AtomicBool,
}

impl Popup {
    pub fn close(&self) {
        self.closed.store(true, Ordering::Release);
        let owner = self.owner.load(Ordering::Acquire);
        if owner != 0 {
            // SAFETY: this transient menu window belongs to the tray worker.
            unsafe {
                PostMessageW(owner as HWND, WM_CANCELMODE, 0, 0);
            }
        }
    }

    pub fn show(&self, x: i32, y: i32, dark: bool) -> Option<usize> {
        if self.closed.load(Ordering::Acquire) {
            return None;
        }
        // SAFETY: the window, HMENU, font, brush and borrowed menu data
        // live on this thread for the entire synchronous popup message loop.
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                null(),
                WS_POPUP,
                x,
                y,
                1,
                1,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            if hwnd.is_null() {
                return None;
            }
            let menu = CreatePopupMenu();
            if menu.is_null() {
                DestroyWindow(hwnd);
                return None;
            }
            self.owner.store(hwnd as isize, Ordering::Release);
            let mut contrast = HIGHCONTRASTW {
                cbSize: size_of::<HIGHCONTRASTW>() as u32,
                ..Default::default()
            };
            let themed = SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                contrast.cbSize,
                (&mut contrast as *mut HIGHCONTRASTW).cast(),
                0,
            ) != 0
                && contrast.dwFlags & HCF_HIGHCONTRASTON == 0;
            let style = Style::new(GetDpiForWindow(hwnd).max(96), dark);
            let brush = CreateSolidBrush(rgb(style.p.surface));
            let info = MENUINFO {
                cbSize: size_of::<MENUINFO>() as u32,
                fMask: MIM_STYLE | MIM_BACKGROUND,
                dwStyle: MNS_NOCHECK,
                hbrBack: brush,
                ..Default::default()
            };
            let custom = themed
                && !brush.is_null()
                && SetMenuInfo(menu, &info) != 0
                && SetWindowSubclass(hwnd, Some(draw), 1, (&style as *const Style) as usize) != 0;
            for (i, label) in style.labels.iter().enumerate() {
                if i == 4 && !custom {
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                }
                // Retain real item strings for accessibility clients.
                AppendMenuW(menu, MF_STRING, i + 1, label.as_ptr());
                if custom {
                    let data = MENUITEMINFOW {
                        cbSize: size_of::<MENUITEMINFOW>() as u32,
                        fMask: MIIM_FTYPE,
                        fType: MFT_OWNERDRAW,
                        ..Default::default()
                    };
                    SetMenuItemInfoW(menu, (i + 1) as u32, 0, &data);
                }
            }
            SetForegroundWindow(hwnd);
            let choice = if self.closed.load(Ordering::Acquire) {
                0
            } else {
                TrackPopupMenuEx(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RIGHTALIGN,
                    x,
                    y,
                    hwnd,
                    null(),
                )
            };
            PostMessageW(hwnd, WM_NULL, 0, 0);
            self.owner.store(0, Ordering::Release);
            if custom {
                RemoveWindowSubclass(hwnd, Some(draw), 1);
            }
            DestroyMenu(menu);
            if !brush.is_null() {
                DeleteObject(brush);
            }
            DestroyWindow(hwnd);
            (1..=5).contains(&choice).then(|| choice as usize - 1)
        }
    }
}

struct Style {
    p: Palette,
    dpi: u32,
    labels: [Vec<u16>; 5],
    font: HFONT,
}
fn rgb(c: Color32) -> u32 {
    u32::from_le_bytes([c.r(), c.g(), c.b(), 0])
}

impl Style {
    fn new(dpi: u32, dark: bool) -> Self {
        let labels = [
            tr!(show_app),
            tr!(return_home),
            tr!(end_preview),
            tr!(end_session),
            tr!(quit_app),
        ]
        .map(|s| s.encode_utf16().chain(Some(0)).collect());
        // SAFETY: the face name is static and the returned font belongs to Style.
        let font = unsafe {
            CreateFontW(
                -(((14 * dpi + 48) / 96) as i32),
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                DEFAULT_PITCH as u32,
                w!("Segoe UI"),
            )
        };
        Self {
            p: Palette::new(dark),
            dpi,
            labels,
            font,
        }
    }
    fn px(&self, v: i32) -> i32 {
        (v * self.dpi as i32 + 48) / 96
    }
    fn height(&self, index: usize) -> i32 {
        self.px(match index {
            0 => 43,
            4 => 51,
            _ => 38,
        })
    }
    fn width(&self) -> i32 {
        self.px(if crate::i18n::current() == crate::i18n::Language::Zh {
            216
        } else {
            267
        })
    }
    fn paint(&self, index: usize, dc: HDC, mut r: RECT, hot: bool) {
        let px = |v| self.px(v);
        let p = self.p;
        let danger = index == 4;
        let ink = if danger {
            p.red
        } else if hot {
            p.blue
        } else {
            p.ink
        };
        let bg = if !hot {
            p.surface
        } else if danger {
            tint(p.red, p.surface, 0.90)
        } else {
            p.wash
        };
        // SAFETY: WM_DRAWITEM provides a valid borrowed DC and item bounds.
        // Stock objects are never deleted. Restore before releasing the font.
        unsafe {
            let state = SaveDC(dc);
            let brush = GetStockObject(DC_BRUSH);
            SetDCBrushColor(dc, rgb(p.surface));
            FillRect(dc, &r, brush);
            if index == 0 {
                r.top += px(5);
            }
            if danger {
                let rule = RECT {
                    left: r.left + px(13),
                    right: r.right - px(13),
                    top: r.top + px(4),
                    bottom: r.top + px(4) + 1,
                };
                SetDCBrushColor(dc, rgb(p.border));
                FillRect(dc, &rule, brush);
                r.top += px(8);
                r.bottom -= px(5);
            }
            if hot {
                SelectObject(dc, brush);
                SelectObject(dc, GetStockObject(NULL_PEN));
                SetDCBrushColor(dc, rgb(bg));
                RoundRect(
                    dc,
                    r.left + px(5),
                    r.top + px(1),
                    r.right - px(5),
                    r.bottom - px(1),
                    px(14),
                    px(14),
                );
            }
            let glyph = [
                Glyph::Home,
                Glyph::Mouse,
                Glyph::Monitor,
                Glyph::Stop,
                Glyph::Power,
            ][index];
            let color = if index == 0 || hot || danger {
                if danger { p.red } else { p.blue }
            } else {
                p.muted
            };
            symbol(
                dc,
                glyph,
                r.left + px(16),
                (r.top + r.bottom - px(18)) / 2,
                px(18),
                color,
                bg,
            );
            if !self.font.is_null() {
                SelectObject(dc, self.font);
            }
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, rgb(ink));
            r.left += px(45);
            r.right -= px(15);
            let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS;
            DrawTextW(dc, self.labels[index].as_ptr(), -1, &mut r, flags);
            if index == 1 {
                SetTextColor(dc, rgb(p.muted));
                DrawTextW(dc, w!("F12"), -1, &mut r, flags | DT_RIGHT);
            }
            RestoreDC(dc, state);
        }
    }
}

impl Drop for Style {
    fn drop(&mut self) {
        // SAFETY: all item draws have restored their DC.
        if !self.font.is_null() {
            unsafe {
                DeleteObject(self.font);
            }
        }
    }
}

#[cfg(test)]
thread_local! {
    static DRAWN: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

unsafe extern "system" fn draw(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: the subclass cannot outlive the stack-owned Style in show().
    // Only the documented menu messages carry these item structures.
    unsafe {
        let style = &*(data as *const Style);
        if msg == WM_MEASUREITEM && l != 0 {
            let m = &mut *(l as *mut MEASUREITEMSTRUCT);
            if m.CtlType == ODT_MENU && (1..=5).contains(&m.itemID) {
                m.itemWidth = style.width() as u32;
                m.itemHeight = style.height(m.itemID as usize - 1) as u32;
                return 1;
            }
        }
        if msg == WM_DRAWITEM && l != 0 {
            let item = &*(l as *const DRAWITEMSTRUCT);
            if item.CtlType == ODT_MENU && (1..=5).contains(&item.itemID) {
                #[cfg(test)]
                DRAWN.set(DRAWN.get() | (1 << item.itemID));
                style.paint(
                    item.itemID as usize - 1,
                    item.hDC,
                    item.rcItem,
                    item.itemState & ODS_SELECTED != 0,
                );
                return 1;
            }
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

// The native menu has no egui texture, so sample the very same Lucide atlas.
fn symbol(dc: HDC, glyph: Glyph, x: i32, y: i32, size: i32, fg: Color32, bg: Color32) {
    let index = glyph as usize;
    let atlas = include_bytes!("../../../web/dist-native/symbols.rgba");
    let mut mask = image::GrayImage::new(64, 64);
    for (i, j, pixel) in mask.enumerate_pixels_mut() {
        let n = ((index / 8 * 64 + j as usize) * 512 + index % 8 * 64 + i as usize) * 4 + 3;
        pixel.0[0] = atlas[n];
    }
    let alpha = image::imageops::resize(
        &mask,
        size as u32,
        size as u32,
        image::imageops::FilterType::Triangle,
    );
    let pixels: Vec<_> = alpha
        .pixels()
        .map(|a| {
            let c = tint(bg, fg, a.0[0] as f32 / 255.);
            [c.b(), c.g(), c.r(), 0]
        })
        .collect();
    let bitmap = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: the top-down BGRX buffer covers the entire source rectangle.
    unsafe {
        SetDIBitsToDevice(
            dc,
            x,
            y,
            size as u32,
            size as u32,
            0,
            0,
            0,
            size as u32,
            pixels.as_ptr().cast(),
            &bitmap,
            DIB_RGB_COLORS,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Language, RENDER_LOCALE};

    // Paint into a blank memory DC. Never read pixels from the desktop.
    #[test]
    fn tray_rows_fit_each_language_in_both_palettes() {
        for lang in [Language::En, Language::Ja, Language::Zh] {
            RENDER_LOCALE.set(Some(lang));
            for dpi in [96, 120, 144, 192] {
                for dark in [false, true] {
                    let style = Style::new(dpi, dark);
                    let width = style.width();
                    let height: i32 = (0..5).map(|n| style.height(n)).sum();
                    // SAFETY: private DIB and DC, sized before drawing, freed after copying.
                    unsafe {
                        let dc = CreateCompatibleDC(null_mut());
                        assert!(!dc.is_null());
                        let format = BITMAPINFO {
                            bmiHeader: BITMAPINFOHEADER {
                                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                                biWidth: width,
                                biHeight: -height,
                                biPlanes: 1,
                                biBitCount: 32,
                                biCompression: BI_RGB,
                                ..Default::default()
                            },
                            ..Default::default()
                        };
                        let mut buffer = null_mut();
                        let dib = CreateDIBSection(
                            dc,
                            &format,
                            DIB_RGB_COLORS,
                            &mut buffer,
                            null_mut(),
                            0,
                        );
                        assert!(!dib.is_null() && !buffer.is_null());
                        let bitmap = SelectObject(dc, dib);
                        let font = SelectObject(dc, style.font);
                        let mut y = 0;
                        for i in 0..5 {
                            let mut r = RECT::default();
                            DrawTextW(
                                dc,
                                style.labels[i].as_ptr(),
                                -1,
                                &mut r,
                                DT_SINGLELINE | DT_CALCRECT | DT_NOPREFIX,
                            );
                            let needed = r.right + style.px(if i == 1 { 100 } else { 60 });
                            assert!(
                                needed <= width,
                                "{lang:?} row {i} {needed} > {width} at {dpi}"
                            );
                            style.paint(
                                i,
                                dc,
                                RECT {
                                    left: 0,
                                    top: y,
                                    right: width,
                                    bottom: y + style.height(i),
                                },
                                i == 1,
                            );
                            y += style.height(i);
                        }
                        GdiFlush();
                        let mut pixels = std::slice::from_raw_parts(
                            buffer as *const u8,
                            (width * height * 4) as usize,
                        )
                        .to_vec();
                        SelectObject(dc, font);
                        SelectObject(dc, bitmap);
                        DeleteObject(dib);
                        DeleteDC(dc);
                        for pixel in pixels.as_chunks_mut::<4>().0 {
                            pixel.swap(0, 2);
                            pixel[3] = 255;
                        }
                        assert!(
                            pixels
                                .as_chunks::<4>()
                                .0
                                .iter()
                                .any(|v| v[0..3] == style.p.wash.to_array()[0..3])
                        );
                        if dpi == 120
                            && let Some(dir) = std::env::var_os("OA_TRAY_OUT")
                        {
                            let name = format!("tray-{lang:?}-{dark}.png");
                            image::save_buffer(
                                std::path::Path::new(&dir).join(name),
                                &pixels,
                                width as u32,
                                height as u32,
                                image::ColorType::Rgba8,
                            )
                            .unwrap();
                        }
                    }
                }
            }
            RENDER_LOCALE.set(None);
        }
    }

    #[test]
    #[ignore = "requires an interactive Windows desktop"]
    fn native_popup_dismiss() {
        use std::{sync::Arc, time::Duration};
        let popup = Arc::new(Popup::default());
        let watchdog = popup.clone();
        let close = std::thread::spawn(move || {
            for _ in 0..100 {
                if watchdog.owner.load(Ordering::Acquire) != 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            assert_ne!(watchdog.owner.load(Ordering::Acquire), 0);
            std::thread::sleep(Duration::from_millis(400));
            watchdog.close();
        });
        DRAWN.set(0);
        assert_eq!(popup.show(420, 420, false), None);
        close.join().unwrap();
        assert_eq!(popup.owner.load(Ordering::Acquire), 0);
        // Only the actual TrackPopupMenuEx owner gets WM_DRAWITEM.
        assert_eq!(DRAWN.get(), 0b111110);
    }
}
