use std::ptr::null;
use windows_sys::Win32::System::{StationsAndDesktops::*, Threading::GetCurrentThreadId};

// Private, never switched to the input desktop. All samples are passed
// directly to our state machine, not sent to the OS or any other process.
pub(crate) struct TestDesktop(HDESK, HDESK);
impl TestDesktop {
    pub(crate) fn open() -> Self {
        let name: Vec<_> = format!(
            "OA-test-{}-{:?}\0",
            std::process::id(),
            std::thread::current().id()
        )
        .encode_utf16()
        .collect();
        // SAFETY: a dedicated test thread without hooks or windows, unique
        // zero-terminated name, no switch or change to the visible desktop.
        unsafe {
            let old = GetThreadDesktop(GetCurrentThreadId());
            assert!(!old.is_null());
            let private = CreateDesktopW(
                name.as_ptr(),
                null(),
                null(),
                0,
                DESKTOP_CREATEWINDOW
                    | DESKTOP_READOBJECTS
                    | DESKTOP_WRITEOBJECTS
                    | DESKTOP_HOOKCONTROL,
                null(),
            );
            assert!(!private.is_null());
            let guard = Self(old, private);
            assert_ne!(SetThreadDesktop(private), 0);
            guard
        }
    }
}
impl Drop for TestDesktop {
    fn drop(&mut self) {
        // SAFETY: all test windows/hooks have been dropped before this guard.
        unsafe {
            SetThreadDesktop(self.0);
            CloseDesktop(self.1);
        }
    }
}
