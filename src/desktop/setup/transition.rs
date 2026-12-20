//! Only the content below the illustration changes. The progress track is
//! indeterminate: a check mark requires an actual success from NSIS.
use super::*;

const FRAME: Duration = Duration::from_millis(16);
const FADE: f64 = 0.12;
const SETTLE: f64 = 0.32;

fn ease(t: f64) -> f32 {
    1. - (1. - t.clamp(0., 1.) as f32).powi(3)
}

#[derive(Clone, Copy)]
pub(super) enum Phase {
    Prompt,
    Working(f64),
    Outcome { start: f64, arrived: f64 },
}

impl Phase {
    pub(super) fn working(self) -> bool {
        matches!(self, Self::Working(_))
    }

    pub(super) fn dot(self, now: f64) -> f32 {
        let travel = |t: f64| 0.5 + 0.5 * (t as f32 * std::f32::consts::TAU).cos();
        let wave = |start: f64, t: f64| ease(start / 1.25) * travel(t - start);
        match self {
            Self::Prompt => ease(now / 1.25),
            Self::Working(start) => wave(start, now),
            Self::Outcome { start, arrived } => {
                let last = wave(start, arrived);
                last + (1. - last) * ease((now - arrived) / 0.24)
            }
        }
    }
}

impl Setup {
    pub(super) fn content(&mut self, ui: &mut Ui, owner: HWND) {
        let r = ui.max_rect();
        let now = ui.input(|i| i.time);
        let motion = ui.style().animation_time > 0.;
        if let Phase::Working(start) = self.phase {
            ui.ctx().request_repaint_after(if motion {
                FRAME
            } else {
                Duration::from_millis(60)
            });
            // File work starts immediately on click, in the bootstrapper.
            // Even a very fast completion should not flash a one-frame loader.
            if (!motion || now - start >= SETTLE)
                && let Some(page) = self.session.as_ref().and_then(session::Session::pending)
            {
                self.phase = Phase::Outcome {
                    start,
                    arrived: now,
                };
                self.page = page;
            }
        }
        self.header(ui, r);
        self.illustration(ui, rect(0., 58., r.width(), 130.));
        ui.painter().hline(
            r.x_range(),
            r.bottom() - 80.,
            Stroke::new(1.0_f32, self.p.border),
        );
        if let Phase::Working(start) = self.phase {
            let elapsed = now - start;
            let visibility = if motion { ease(elapsed / FADE) } else { 1. };
            if visibility < 1. {
                ui.scope_builder(UiBuilder::new().max_rect(r).disabled(), |child| {
                    child.set_opacity(1. - visibility);
                    self.form(child, owner);
                });
            }
            self.working(ui, r, elapsed, visibility, motion);
        } else {
            let elapsed = if let Phase::Outcome { start, arrived } = self.phase {
                let elapsed = now - arrived;
                if motion && elapsed < FADE {
                    self.working(ui, r, now - start, 1. - ease(elapsed / FADE), true);
                }
                elapsed
            } else {
                1.
            };
            let visibility = if motion {
                ease((elapsed - 0.04) / 0.22)
            } else {
                1.
            };
            if visibility < 1. {
                ui.ctx().request_repaint_after(FRAME);
            }
            ui.scope_builder(UiBuilder::new().max_rect(r), |body| {
                if visibility < 0.5 {
                    body.disable();
                }
                body.set_opacity(visibility);
                if self.page.success() {
                    self.complete(body, visibility, elapsed);
                } else {
                    self.form(body, owner);
                }
            });
        }
        outline(ui.painter(), r, 2, self.p.border);
    }

    fn working(&self, ui: &Ui, r: Rect, elapsed: f64, visibility: f32, motion: bool) {
        let c = ui.painter();
        let p = self.p;
        let mid = pos2(r.center().x, (188. + r.bottom() - 80.) / 2.);
        let (heading, _, action) = self.operation.content();
        let label = if self.operation == Page::Edit {
            action
        } else {
            heading
        };
        text(
            c,
            mid - vec2(0., 15.),
            Align2::CENTER_CENTER,
            format!("{label}…"),
            19.,
            true,
            p.ink.gamma_multiply(visibility),
        );
        let track = Rect::from_center_size(mid + vec2(0., 20.), vec2(272., 5.));
        c.rect_filled(track, 3, p.wash.gamma_multiply(visibility));
        let t = if motion {
            0.5 - 0.5 * (elapsed as f32 * 5.).cos()
        } else {
            0.5
        };
        c.rect_filled(
            rect(
                track.left() + t * (track.width() - 76.),
                track.top(),
                76.,
                track.height(),
            ),
            3,
            p.blue.gamma_multiply(visibility),
        );
    }

    fn complete(&mut self, ui: &mut Ui, visibility: f32, elapsed: f64) {
        let p = self.p;
        let r = ui.max_rect();
        let (heading, desc, _) = if self.operation == Page::Edit {
            (tr!(setup_updated), tr!(setup_keep), tr!(done))
        } else {
            self.page.content()
        };
        let tall = r.height() > 480.;
        let x = r.center().x;
        let y = (188. + r.bottom() - 80.) / 2. + 8. * (1. - visibility);
        let c = ui.painter();
        let center = pos2(x, y - if tall { 68. } else { 36. });
        let radius = if tall { 27. } else { 18. };
        c.circle_filled(
            center,
            radius * (0.8 + visibility * 0.2),
            tint(p.surface, p.green, 0.12),
        );
        // Draw both legs in sequence, from the same anchor at any DPI.
        let a = center + vec2(-0.48, 0.) * radius;
        let b = center + vec2(-0.12, 0.36) * radius;
        let d = center + vec2(0.52, -0.36) * radius;
        let stroke = Stroke::new(radius * 0.14, p.green);
        c.line_segment([a, a + (b - a) * (visibility * 3.).min(1.)], stroke);
        if visibility > 1. / 3. {
            c.line_segment([b, b + (d - b) * (1.5 * visibility - 0.5)], stroke);
        }
        let title_y = y + if tall { -12. } else { 9. };
        text(
            c,
            pos2(x, title_y),
            Align2::CENTER_CENTER,
            heading,
            21.,
            true,
            p.ink,
        );
        text(
            c,
            pos2(x, title_y + 31.),
            Align2::CENTER_CENTER,
            desc,
            14.,
            false,
            p.muted,
        );
        if tall {
            self.location.show(
                ui,
                rect(30., y + 45., r.width() - 60., 43.),
                false,
                HWND::default(),
                p,
            );
        }
        let launch = self.open && self.page != Page::Removed;
        let width = if launch { 208. } else { 146. };
        let y = r.bottom() - 62.;
        text(
            ui.painter(),
            pos2(30., y + 21.),
            Align2::LEFT_CENTER,
            concat!("Omni Arrow   ·   v", env!("CARGO_PKG_VERSION")),
            13.,
            false,
            p.muted,
        );
        let pressed = button(
            ui,
            rect(r.right() - width - 30., y, width, 42.),
            if launch { tr!(show_app) } else { tr!(done) },
            Some(if launch { Glyph::Play } else { Glyph::Check }),
            Kind::Solid,
            true,
            p,
        )
        .clicked();
        if launch && elapsed < 1. {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(1. - elapsed));
        }
        if pressed || (launch && elapsed >= 1.) {
            self.result.store(64, Ordering::Release);
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handoff_never_teleports_the_indicator() {
        for start in [0.1, 0.6, 2.] {
            let pending = Phase::Working(start);
            assert_eq!(pending.dot(start), Phase::Prompt.dot(start));
            for duration in [SETTLE, 0.5, 4.6] {
                let arrived = start + duration;
                let done = Phase::Outcome { start, arrived };
                assert_eq!(done.dot(arrived), pending.dot(arrived));
                assert_eq!(done.dot(arrived + 0.3), 1.);
            }
        }
    }
}
