//! A key-up on a different input desktop is invisible to our hooks. Query
//! only whether our own desktop is receiving input. No access to the other
//! desktop is needed. Check on the existing mouse timer outside callbacks.
use super::*;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::{StationsAndDesktops::*, Threading::GetCurrentThreadId};

pub(super) struct Access {
    next: Instant,
    active: bool,
}

impl Default for Access {
    fn default() -> Self {
        Self {
            next: Instant::now(),
            active: true,
        }
    }
}

impl Access {
    pub fn attach(router: &Shared, keys: &keyboard::SharedKeys) -> Self {
        // Reconcile the actual desktop even if a pump was restarted while
        // locked. Hook installation alone doesn't make this desktop active.
        let active = receiving_input();
        let mut state = Self {
            next: Instant::now() + Duration::from_millis(125),
            active: !active,
        };
        state.observe(active, router, keys);
        state
    }

    pub fn active(&mut self, router: &Shared, keys: &keyboard::SharedKeys) -> bool {
        let now = Instant::now();
        if now >= self.next {
            self.next = now + Duration::from_millis(125);
            self.observe(receiving_input(), router, keys);
        }
        self.active
    }

    pub(super) fn observe(&mut self, active: bool, router: &Shared, keys: &keyboard::SharedKeys) {
        if self.active && !active {
            let mut router = router.lock();
            *keys.lock() = keys::Keys::default();
            router.input_desktop_lost();
        } else if !self.active && active {
            router.lock().desktop_resumed();
        }
        self.active = active;
    }
}

pub(super) fn receiving_input() -> bool {
    let mut active: i32 = 0;
    // SAFETY: borrowed desktop of this thread. UOI_IO fills a Win32 BOOL.
    // A failed query is not permission to route to a different desktop.
    unsafe {
        let desktop = GetThreadDesktop(GetCurrentThreadId());
        !desktop.is_null()
            && GetUserObjectInformationW(
                desktop,
                UOI_IO,
                (&raw mut active).cast(),
                size_of_val(&active) as u32,
                null_mut(),
            ) != 0
            && active != 0
    }
}
