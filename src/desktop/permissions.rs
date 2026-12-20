//! All native requests start with an action in the foreground Mac window.
//! Background workers can preflight but cannot request screen recording.
use super::{
    dialogs::{action, label, note},
    *,
};
use crate::preview::{self, Stage};
use objc2_app_kit::NSWorkspace;
use objc2_foundation::{NSString, NSURL};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightListenEventAccess() -> bool;
    fn CGPreflightPostEventAccess() -> bool;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestPostEventAccess() -> bool;
    fn CGRequestListenEventAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

#[derive(Clone, Copy, PartialEq)]
enum Access {
    Receive,
    Host,
    Listen,
    Screen,
    Files,
    Network,
}

impl Access {
    fn name(self) -> &'static str {
        match self {
            Self::Receive | Self::Host => tr!(permit_access),
            Self::Listen => tr!(permit_listen),
            Self::Screen => tr!(permit_screen),
            Self::Files => tr!(permit_files),
            Self::Network => tr!(permit_network),
        }
    }
    fn purpose(self) -> &'static str {
        match self {
            Self::Receive => tr!(permit_control_why),
            Self::Host => tr!(permit_host_why),
            Self::Listen => tr!(permit_listen_why),
            Self::Screen => tr!(permit_screen_why),
            Self::Files => tr!(permit_wall_why),
            Self::Network => tr!(permit_network_why),
        }
    }
    fn settings(self) {
        let pane = match self {
            Self::Receive | Self::Host => "Accessibility",
            Self::Listen => "ListenEvent",
            Self::Screen => "ScreenCapture",
            Self::Files => "FilesAndFolders",
            Self::Network => "LocalNetwork",
        };
        // Show the manual path in the dialog as well. Some releases open
        // Privacy & Security without selecting the requested subpage.
        let base = "x-apple.systempreferences:com.apple.preference.security";
        let workspace = NSWorkspace::sharedWorkspace();
        for link in [format!("{base}?Privacy_{pane}"), base.to_owned()] {
            if NSURL::URLWithString(&NSString::from_str(&link))
                .is_some_and(|url| workspace.openURL(&url))
            {
                break;
            }
        }
    }
    fn explain(self, ui: &mut Ui, p: Palette) {
        label(ui, self.name(), p);
        note(ui, self.purpose(), p);
        ui.add_space(4.);
        if self == Self::Files {
            note(ui, tr!(permit_wall_steps), p);
        }
        label(ui, &tr!(permit_path, self.name()), p);
        if self != Self::Files {
            note(ui, tr!(permit_toggle), p);
        }
        if matches!(self, Self::Host | Self::Receive | Self::Listen) {
            note(ui, tr!(permit_add), p);
        }
        ui.add_space(6.);
    }
    fn settings_button(self, ui: &mut Ui, kind: Kind, p: Palette) {
        if action(
            ui,
            tr!(permit_settings),
            Some(Glyph::Settings),
            kind,
            true,
            p,
        ) {
            self.settings();
        }
    }
}

fn missing_input(join: bool) -> Option<Access> {
    // SAFETY: the preflight functions take no arguments and do not prompt.
    unsafe {
        if !CGPreflightPostEventAccess() {
            Some(if join { Access::Receive } else { Access::Host })
        } else if !join && !CGPreflightListenEventAccess() {
            Some(Access::Listen)
        } else {
            None
        }
    }
}

pub(super) fn request_screen_if_needed() {
    // SAFETY: called from the Mac UI thread on a local live-preview action.
    unsafe {
        if !CGPreflightScreenCaptureAccess() {
            CGRequestScreenCaptureAccess();
        }
    }
}

impl Window {
    pub(super) fn input_permission(&mut self, ui: &mut Ui, join: bool, p: Palette) -> bool {
        // Synthetic preview scenes and the unit test runner must never
        // depend on the permission state of the machine running them.
        if cfg!(test) {
            return false;
        }
        #[cfg(feature = "ui-preview")]
        if !super::preview::scene().is_empty() {
            return false;
        }
        let Some(access) = missing_input(join) else {
            if self.error == tr!(permit_still_blocked) {
                self.error.clear();
            }
            return false;
        };
        access.explain(ui, p);
        if action(
            ui,
            tr!(permit_action),
            Some(Glyph::Shield),
            Kind::Solid,
            true,
            p,
        ) {
            // SAFETY: only a local UI gesture requests this specific permission.
            unsafe {
                if access == Access::Listen {
                    CGRequestListenEventAccess();
                } else {
                    CGRequestPostEventAccess();
                }
            }
            self.error.clear();
            ui.ctx().request_repaint();
        }
        access.settings_button(ui, Kind::Line, p);
        if action(
            ui,
            tr!(permit_retry),
            Some(Glyph::Refresh),
            Kind::Quiet,
            true,
            p,
        ) {
            self.error = if missing_input(join) == Some(access) {
                tr!(permit_still_blocked).to_owned()
            } else {
                String::new()
            };
            ui.ctx().request_repaint();
        }
        true
    }

    pub(super) fn network_permission(&self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        note(ui, Access::Network.purpose(), p);
        if !s.problem.is_empty() || !self.error.is_empty() {
            note(ui, &tr!(permit_path, Access::Network.name()), p);
            Access::Network.settings_button(ui, Kind::Line, p);
        }
        ui.add_space(4.);
    }

    pub(super) fn permission_link(&mut self, ui: &mut Ui, session: u64, mode: Mode, p: Palette) {
        if action(
            ui,
            tr!(permit_help),
            Some(Glyph::Shield),
            Kind::Line,
            true,
            p,
        ) {
            self.begin_confirmation(Panel::Permission(session, mode));
        }
    }

    pub(super) fn view_permission(&mut self, ui: &mut Ui, session: u64, mode: Mode, p: Palette) {
        let Some(peer) = self
            .view_peer(session)
            .filter(|peer| peer.info().grant == mode)
        else {
            self.dismiss();
            return;
        };
        let wall = mode == Mode::Wallpaper;
        let access = if wall { Access::Files } else { Access::Screen };
        let state = preview::wall_stage();
        if wall && state == Some(Stage::NoCover) {
            self.dismiss();
            self.toast(ui.ctx(), tr!(fallback_cover));
            return;
        }
        // SAFETY: preflight only. No request from a timer or on dialog open.
        let ready = if wall {
            state == Some(Stage::Allowed)
        } else {
            unsafe { CGPreflightScreenCaptureAccess() }
        };
        if ready {
            self.dismiss();
            self.toast(ui.ctx(), tr!(permit_checked));
            return;
        }
        let denied = wall && state == Some(Stage::Denied);
        if denied {
            ui.label(
                RichText::new(tr!(permit_wall_hint))
                    .font(font(14., true))
                    .color(p.red),
            );
        }
        access.explain(ui, p);
        note(ui, tr!(use_local_input), p);
        let waiting = wall && matches!(state, Some(Stage::Reading | Stage::Requested));
        let title = if waiting {
            tr!(preparing)
        } else if wall {
            tr!(permit_wall_read)
        } else {
            tr!(permit_retry)
        };
        // Keep the labels and order stable. A previous denial can survive
        // an app restart, so Settings must also be reachable on first open.
        let (read_kind, settings_kind) = if denied {
            (Kind::Line, Kind::Solid)
        } else {
            (Kind::Solid, Kind::Line)
        };
        if action(ui, title, Some(Glyph::Shield), read_kind, !waiting, p) {
            self.error.clear();
            if wall {
                preview::request_wallpaper();
            } else {
                request_screen_if_needed();
                // SAFETY: check the current permission after the request.
                if !unsafe { CGPreflightScreenCaptureAccess() } {
                    self.error = tr!(permit_still_blocked).into();
                }
            }
        }
        access.settings_button(ui, settings_kind, p);
        if action(
            ui,
            if wall {
                tr!(permit_wall_skip)
            } else {
                tr!(cancel)
            },
            None,
            Kind::Quiet,
            true,
            p,
        ) {
            if wall && session == 0 {
                peer.select(Mode::Static);
                peer.allow(Mode::Static);
            }
            self.dismiss();
        }
        ui.ctx().request_repaint_after(Duration::from_millis(300));
    }
}
