//! Windows must park its own cursor before exporting the first move. A
//! failed park is a rejected local gesture, never a completed handoff.
use super::*;
pub(crate) mod relay;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub(crate) enum Recovery {
    Keyboard,
    Pointer,
    MouseGap,
    Retrying,
}

#[derive(Default, PartialEq, Eq)]
enum Pump {
    // Pure routers and other hosts have no Windows parking thread.
    #[default]
    Detached,
    Running,
    Restarting,
}

#[derive(Default)]
pub(super) struct CaptureState {
    pump: Pump,
    generation: u64,
    entry: Option<(String, Point)>,
    pub(super) desktop_inactive: bool,
    recovery: Option<(Recovery, Instant)>,
    relay: relay::Control,
}

impl CaptureState {
    pub(super) fn stage(&mut self, from: &str, to: &str, at: Point) -> bool {
        self.cancel_entry();
        if self.pump == Pump::Running && from == LOCAL && to != LOCAL {
            self.generation = self.generation.wrapping_add(1);
            self.entry = Some((to.into(), at));
            return true;
        }
        false
    }

    pub(super) fn cancel_entry(&mut self) {
        self.entry = None;
    }

    pub(super) fn cancel_entry_to(&mut self, id: &str) {
        if self
            .entry
            .as_ref()
            .is_some_and(|(pending, _)| pending == id)
        {
            self.cancel_entry();
        }
    }

    pub(super) fn offline(&self) -> bool {
        self.desktop_inactive || self.pump == Pump::Restarting
    }

    pub(super) fn notice(&mut self, kind: Recovery) {
        self.recovery = Some((kind, Instant::now()));
    }
}

impl Router {
    pub(crate) fn capture_ready(&mut self) {
        // The worker being ready doesn't grant access to a locked desktop.
        self.capture.pump = Pump::Running;
    }

    pub(crate) fn desktop_resumed(&mut self) {
        self.capture.desktop_inactive = false;
    }

    pub(crate) fn entry_pending(&self) -> bool {
        self.capture.entry.is_some()
    }

    pub(crate) fn entry_ticket(&self) -> Option<u64> {
        self.entry_pending().then_some(self.capture.generation)
    }

    pub(crate) fn cursor_parked(&mut self, ticket: u64) -> bool {
        if ticket == self.capture.generation
            && let Some((id, at)) = self.capture.entry.take()
        {
            // Rebuild, disconnect, desktop changes and reclaim all invalidate
            // the plan under this same lock. Never recreate an old route.
            self.commit_mouse(&id, at);
            self.clear_compatibility_hint();
            self.dismiss_recovery();
        }
        self.focus.mouse != LOCAL
    }

    pub(crate) fn reject_entry(&mut self, ticket: u64) -> bool {
        if self.entry_ticket() != Some(ticket) {
            return false;
        }
        // No peer has received a move yet. An independently pinned keyboard
        // and previously queued strokes still have known, valid owners.
        self.capture.cancel_entry();
        self.capture.notice(Recovery::Pointer);
        true
    }

    pub(crate) fn capture_failed(
        &mut self,
        kind: Recovery,
        held: impl Iterator<Item = (u16, bool)>,
    ) {
        debug_assert!(kind != Recovery::Keyboard);
        self.capture.cancel_entry();
        // The old owner may have just changed to LOCAL while the OS was
        // placing the return cursor. Cancel its unsent tail as well.
        for (id, (_, out)) in &self.peers {
            let mut b = out.buffer.lock();
            if !b.closed
                && !b.input_paused
                && (id == &self.focus.mouse || id == &self.focus.keyboard || !b.events.is_empty())
            {
                b.cancel_input();
                out.ready.notify_one();
            }
        }
        if self.focus.keyboard != LOCAL {
            self.request_keyboard_check();
        }
        self.focus = Focus::default();
        self.keyboard.recover(held);
        if kind == Recovery::Pointer {
            // The hook is still healthy and will receive the physical up.
            self.buttons.cancel_remote();
        } else {
            // A gap in capture can lose even a local button-up. A stale
            // button would otherwise prevent every subsequent crossing.
            self.buttons.interrupted();
        }
        // No delayed warp or replay. Give the pointer back where it is.
        self.warp = None;
        if kind == Recovery::Retrying {
            self.capture.pump = Pump::Restarting;
            self.capture.recovery = None;
        } else {
            self.capture.notice(kind);
        }
        self.publish_board();
    }

    pub(crate) fn recovery(&self) -> Option<Recovery> {
        if self.capture.pump == Pump::Restarting {
            return Some(Recovery::Retrying);
        }
        let (kind, when) = self.capture.recovery?;
        (when.elapsed() < Duration::from_secs(6)).then_some(kind)
    }

    pub(crate) fn dismiss_recovery(&mut self) {
        self.capture.recovery = None;
    }

    #[cfg(test)]
    pub(crate) fn recently_recovered(&self) -> bool {
        self.recovery().is_some()
    }
}
