//! A process can have only one raw-input target per device class. Borrow
//! the application's keyboard registration *only* while routing away, and
//! put it back unless another owner has since changed it. No RIDEV_NOLEGACY,
//! no device list, no scan codes, no forwarding from WM_INPUT.
use super::*;
use windows_sys::{Win32::UI::Input::*, core::w};

const SIZE: u32 = size_of::<RAWINPUTDEVICE>() as u32;
const KEYBOARD: (u16, u16) = (1, 6);

fn registration() -> Option<Option<RAWINPUTDEVICE>> {
    let mut count = 0;
    // SAFETY: the first call queries the buffer length. The second call
    // either fits in that allocation or fails if the table grew.
    unsafe {
        if GetRegisteredRawInputDevices(null_mut(), &mut count, SIZE) == u32::MAX {
            return None;
        }
        if count == 0 {
            return Some(None);
        }
        let mut rows = vec![RAWINPUTDEVICE::default(); count as usize];
        let n = GetRegisteredRawInputDevices(rows.as_mut_ptr(), &mut count, SIZE);
        Some(
            rows.get(..n as usize)?
                .iter()
                .copied()
                .find(|d| (d.usUsagePage, d.usUsage) == KEYBOARD),
        )
    }
}

pub(super) struct Watch {
    window: HWND,
    restore: RAWINPUTDEVICE,
}

impl Watch {
    pub fn start() -> Option<Self> {
        let prior = registration()?;
        if prior.is_some_and(|d| d.dwFlags & !(RIDEV_INPUTSINK | RIDEV_DEVNOTIFY) != 0) {
            return None;
        }
        let mut device = RAWINPUTDEVICE {
            usUsagePage: KEYBOARD.0,
            usUsage: KEYBOARD.1,
            dwFlags: RIDEV_REMOVE,
            hwndTarget: null_mut(),
        };
        let restore = prior.unwrap_or(device);
        // SAFETY: STATIC is a built-in class with no borrowed window data.
        // The owning pump creates, dispatches to and destroys this window.
        unsafe {
            let window = CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if window.is_null() {
                return None;
            }
            device.dwFlags = RIDEV_INPUTSINK;
            device.hwndTarget = window;
            if RegisterRawInputDevices(&device, 1, SIZE) == 0 {
                DestroyWindow(window);
                return None;
            }
            Some(Self { window, restore })
        }
    }

    pub(super) fn is_registered(&self) -> bool {
        registration().is_some_and(|d| d.is_some_and(|r| r.hwndTarget == self.window))
    }

    pub fn missed(&self, msg: &MSG, last: Option<u32>) -> bool {
        if msg.hwnd != self.window || msg.message != WM_INPUT || !unmatched(msg.time, last) {
            return false;
        }
        let mut head = RAWINPUTHEADER::default();
        let size = size_of::<RAWINPUTHEADER>() as u32;
        let mut len = size;
        // SAFETY: WM_INPUT lParam is valid before dispatch. RID_HEADER
        // accesses metadata only and the buffer has exactly that size.
        let read = unsafe {
            GetRawInputData(
                msg.lParam as HRAWINPUT,
                RID_HEADER,
                (&raw mut head).cast(),
                &mut len,
                size,
            )
        };
        read == size && head.dwType == RIM_TYPEKEYBOARD && !head.hDevice.is_null()
    }
}

fn unmatched(time: u32, last: Option<u32>) -> bool {
    // Message times are millisecond ticks, with rollover and queue lag.
    last.is_none_or(|seen| (time.wrapping_sub(seen) as i32) > 0)
}

impl Drop for Watch {
    fn drop(&mut self) {
        let ours = self.is_registered();
        // SAFETY: restore only our own registration and close our own window.
        unsafe {
            if ours {
                RegisterRawInputDevices(&self.restore, 1, SIZE);
            }
            DestroyWindow(self.window);
        }
    }
}

#[test]
fn message_lag_and_tick_rollover_are_not_mistaken_for_missing_input() {
    assert!(unmatched(20, None));
    assert!(!unmatched(20, Some(20)));
    assert!(!unmatched(18, Some(20)));
    assert!(!unmatched(u32::MAX - 2, Some(5)));
    assert!(unmatched(5, Some(u32::MAX - 2)));
}
