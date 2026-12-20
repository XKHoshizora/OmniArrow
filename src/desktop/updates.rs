//! Daily checks fetch release metadata on a worker. Download and activation
//! each require a separate action in the local desktop window.
use super::dialogs::{action, label, note, toggle};
use super::*;
use crate::update::{self, Problem, State};

impl Window {
    fn check_release(&mut self) {
        if self.save(Preferences {
            last_check: update::now(),
            ..self.prefs
        }) {
            self.updater.check();
        }
    }

    pub(super) fn pending_version(&self) -> Option<&str> {
        match &self.updater.state {
            State::Available(r) | State::Ready(r) => Some(&r.version),
            _ => None,
        }
    }

    pub(super) fn update_tick(&mut self, ctx: &Context) {
        if self.updater.poll() {
            self.quit(ctx);
            return;
        }
        if self.prefs.auto_check
            && !self.background.get()
            && !self.ending
            && matches!(
                self.updater.state,
                State::Idle | State::Current | State::Failed(_)
            )
        {
            let next = self
                .prefs
                .last_check
                .saturating_add(86400)
                .saturating_sub(update::now());
            if next > 0 {
                ctx.request_repaint_after(Duration::from_secs(next.min(86400)));
            }
        }
        if self.updater.busy() {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if !self.background.get()
            && !self.ending
            && !self.auto_attempted
            && matches!(
                self.updater.state,
                State::Idle | State::Current | State::Failed(_)
            )
            && update::due(self.prefs.auto_check, self.prefs.last_check, update::now())
        {
            self.auto_attempted = true;
            self.check_release();
        } else if self.auto_attempted && !update::due(true, self.prefs.last_check, update::now()) {
            self.auto_attempted = false;
        }
    }

    pub(super) fn update_settings(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let (header, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.), Sense::hover());
        let mark = Rect::from_center_size(header.left_center() + vec2(25., 0.), Vec2::splat(46.));
        ui.painter().rect_filled(mark, 12, p.wash);
        icon(ui.painter(), Glyph::Refresh, mark.center(), 23., p.blue);
        let origin = header.left_center() + vec2(63., 0.);
        text(
            ui.painter(),
            origin - vec2(0., 12.),
            Align2::LEFT_CENTER,
            "Omni Arrow",
            17.,
            true,
            p.ink,
        );
        text(
            ui.painter(),
            origin + vec2(0., 12.),
            Align2::LEFT_CENTER,
            tr!(version_current, update::CURRENT),
            13.,
            false,
            p.muted,
        );
        match &self.updater.state {
            State::Idle | State::Failed(_) | State::Current | State::Installer => {
                if let State::Failed(reason) = self.updater.state {
                    let caption = match reason {
                        Problem::Network => tr!(update_failure),
                        Problem::Unverified => tr!(update_rejected),
                        Problem::Unsupported => tr!(update_unsupported),
                        Problem::Install => tr!(update_install_failed),
                        Problem::Cancelled => tr!(update_safety),
                    };
                    ui.label(RichText::new(caption).font(font(14., false)).color(p.red));
                } else if matches!(self.updater.state, State::Current) {
                    label(ui, tr!(version_ok), p);
                } else if matches!(self.updater.state, State::Installer) {
                    note(ui, tr!(update_installer), p);
                }
                if action(
                    ui,
                    tr!(check_updates),
                    Some(Glyph::Refresh),
                    Kind::Solid,
                    true,
                    p,
                ) {
                    self.check_release();
                }
            }
            State::Checking => {
                action(
                    ui,
                    tr!(update_busy),
                    Some(Glyph::Refresh),
                    Kind::Line,
                    false,
                    p,
                );
            }
            State::Available(release) => {
                label(ui, &tr!(version_new, release.version), p);
                let mb = format!("{:.1}", release.size() as f64 / 1_048_576.);
                if action(
                    ui,
                    &tr!(update_download, mb),
                    Some(Glyph::Minimize),
                    Kind::Solid,
                    true,
                    p,
                ) {
                    self.updater.download();
                }
            }
            State::Downloading(_) => {
                let percent = self.updater.percent();
                label(ui, &tr!(update_downloading, percent), p);
                let (track, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 6.), Sense::hover());
                ui.painter().rect_filled(track, 3, p.wash);
                let mut bar = track;
                bar.max.x = bar.min.x + bar.width() * percent as f32 / 100.;
                ui.painter().rect_filled(bar, 3, p.blue);
                if action(ui, tr!(cancel), None, Kind::Line, true, p) {
                    self.updater.cancel();
                }
            }
            State::Ready(release) => {
                label(ui, &tr!(update_ready, release.version), p);
                let idle = (s.role == "idle" || s.reconnecting) && self.busy.is_none();
                if !idle {
                    note(ui, tr!(update_idle), p);
                }
                let confirm = if release.package_manager() {
                    tr!(update_deb)
                } else {
                    tr!(update_restart)
                };
                if action(ui, confirm, Some(Glyph::Refresh), Kind::Solid, idle, p)
                    && let Some(dir) = self.path.parent()
                    && self.app.idle_for_install()
                {
                    self.updater.install(dir.to_owned());
                    ui.ctx().request_repaint();
                } else if action(ui, tr!(update_reset), None, Kind::Quiet, true, p) {
                    self.updater.cancel();
                }
            }
            State::Installing => {
                label(ui, tr!(update_progress), p);
            }
        }
        ui.add_space(6.);
        ui.separator();
        let mut on = self.prefs.auto_check;
        if toggle(ui, tr!(auto_update), &mut on, p)
            && self.save(Preferences {
                auto_check: on,
                ..self.prefs
            })
        {
            self.auto_attempted = false;
        }
        note(ui, tr!(updates_intro), p);
    }
}
