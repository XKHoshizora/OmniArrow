use super::*;
#[path = "windows/engine.rs"]
mod engine;
pub(super) use engine::using_cover;
use std::{path::Path, ptr::null_mut};
use windows_sys::Win32::{
    Graphics::Gdi::*, System::StationsAndDesktops::*, UI::WindowsAndMessaging::*,
};

pub(super) fn unlocked() -> bool {
    // Refuse the lock screen, secure prompts and other input desktops.
    unsafe {
        let desktop = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        if desktop.is_null() {
            return false;
        }
        let mut buf = [0u16; 64];
        let mut len = 0;
        let ok = GetUserObjectInformationW(
            desktop,
            UOI_NAME,
            buf.as_mut_ptr().cast(),
            size_of_val(&buf) as u32,
            &mut len,
        );
        CloseDesktop(desktop);
        ok != 0
            && String::from_utf16_lossy(&buf[..buf.iter().position(|v| *v == 0).unwrap_or(0)])
                .eq_ignore_ascii_case("default")
    }
}

pub(super) fn capture(mode: Mode) -> Option<Frame> {
    match mode {
        Mode::Wallpaper => {
            if let Some(folder) = engine::active_folder() {
                return engine::cover(&folder);
            }
            engine::no_cover();
            let mut path = [0u16; 32768];
            if unsafe {
                SystemParametersInfoW(
                    SPI_GETDESKWALLPAPER,
                    path.len() as u32,
                    path.as_mut_ptr().cast(),
                    0,
                )
            } == 0
            {
                return None;
            }
            let path = String::from_utf16(&path[..path.iter().position(|v| *v == 0)?]).ok()?;
            wallpaper(Path::new(&path))
        }
        Mode::Live => screen(),
        _ => None,
    }
}

fn screen() -> Option<Frame> {
    // Stretch directly into a top-down thumbnail. Never allocate a full desktop bitmap.
    unsafe {
        let src = GetDC(null_mut());
        if src.is_null() {
            return None;
        }
        let dc = CreateCompatibleDC(src);
        if dc.is_null() {
            ReleaseDC(null_mut(), src);
            return None;
        }
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: W as i32,
                biHeight: -(H as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(src, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut result = None;
        if !bitmap.is_null() && !bits.is_null() {
            let prev = SelectObject(dc, bitmap);
            if !prev.is_null() {
                SetStretchBltMode(dc, HALFTONE);
                SetBrushOrgEx(dc, 0, 0, null_mut());
                let w = GetSystemMetrics(SM_CXSCREEN);
                let h = GetSystemMetrics(SM_CYSCREEN);
                if w > 0
                    && h > 0
                    && StretchBlt(dc, 0, 0, W as i32, H as i32, src, 0, 0, w, h, SRCCOPY) != 0
                    && GdiFlush() != 0
                {
                    let data = std::slice::from_raw_parts(bits.cast::<u8>(), 4 * W * H);
                    result = Some(pack(|x, y| {
                        let i = 4 * (y * W + x);
                        [data[i + 2], data[i + 1], data[i]]
                    }));
                }
                SelectObject(dc, prev);
            }
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        ReleaseDC(null_mut(), src);
        result
    }
}
