//! Actions stay local to the selected card. Ending a session and forgetting
//! an identity are intentionally on different surfaces.
use super::*;

#[derive(Clone)]
pub(super) struct Menu {
    pub id: String,
    pub opened: f64,
    pub focus: Option<usize>,
}

impl Window {
    fn device_action(&mut self, ui: &Ui, d: &Device, action: &str) {
        self.workspace.menu = None;
        if self.command(Command {
            action: action.into(),
            id: d.id.clone(),
            ..Default::default()
        }) && action == "disconnect"
        {
            self.toast(ui.ctx(), tr!(device_offline, d.name));
        }
        ui.ctx().request_repaint();
    }

    pub(super) fn card_resume(
        &mut self,
        ui: &mut Ui,
        d: &Device,
        r: Rect,
        p: Palette,
        enabled: bool,
    ) {
        if r.width() < 70. || r.height() < 52. {
            return;
        }
        let label = tr!(resume_input);
        let width = measure(ui.painter(), label, 12., true) + 38.;
        let full = r.width() >= width + 70. && r.height() >= 97.;
        let small = r.height() < 94. || r.width() < 110.;
        let label_width = measure(ui.painter(), tr!(resume_short), 11., true) + 32.;
        let area = if small {
            Rect::from_center_size(
                r.center_bottom() - vec2(0., 18.),
                vec2(label_width.min(r.width() - 12.), 22.),
            )
        } else {
            Rect::from_min_size(
                pos2(
                    r.right() - if full { width } else { 26. } - 7.,
                    r.top() + 7.,
                ),
                vec2(if full { width } else { 26. }, 25.),
            )
        };
        let res = target(ui, area, ("play", &d.id), label, enabled, Sense::click())
            .on_hover_text(tr!(restore_tip));
        let c = ui.painter();
        c.rect_filled(area, 8, if res.hovered() { p.wash } else { p.surface });
        icon(
            c,
            Glyph::Play,
            if small && area.width() < label_width {
                area.center()
            } else {
                area.left_center() + vec2(13., 0.)
            },
            14.,
            p.blue,
        );
        if small && area.width() >= label_width {
            text(
                c,
                area.left_center() + vec2(23., 0.),
                Align2::LEFT_CENTER,
                tr!(resume_short),
                11.,
                true,
                p.blue,
            );
        }
        if full {
            text(
                c,
                area.left_center() + vec2(25., 0.),
                Align2::LEFT_CENTER,
                label,
                12.,
                true,
                p.blue,
            );
        }
        if enabled && res.clicked() {
            self.device_action(ui, d, "resumeInput");
        }
    }

    pub(super) fn card_menu(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        s: &Snapshot,
        space: &space::Space,
        p: Palette,
    ) {
        let Some(mut menu) = self.workspace.menu.clone() else {
            return;
        };
        let Some(d) = device(s, &menu.id) else {
            self.workspace.menu = None;
            return;
        };
        if self.panel != Panel::Main || ui.input(|i| i.key_pressed(Key::Escape) || !i.focused) {
            self.workspace.menu = None;
            return;
        }
        let card = space.screen(&d.id, s.positions[&d.id], s.positions[LOCAL]);
        let paused = s.paused.contains(&d.id);
        let preview = self
            .app
            .previews
            .all()
            .iter()
            .find(|v| v.session != 0 && v.device.id == d.id)
            .map(|v| v.session);
        let mut items = vec![if paused {
            (
                Glyph::Play,
                tr!(resume_input),
                "resumeInput",
                tr!(restore_tip),
            )
        } else {
            (Glyph::Pause, tr!(pause_input), "pauseInput", tr!(pause_tip))
        }];
        if preview.is_some() {
            items.push((Glyph::Monitor, tr!(configure_view), "view", ""));
        }
        items.push((Glyph::Move, tr!(position_details), "details", ""));
        if d.online {
            items.push((
                Glyph::Unlink,
                tr!(device_disconnect),
                "disconnect",
                tr!(disconnect_tip),
            ));
        }
        let width = (items
            .iter()
            .map(|(_, name, ..)| measure(ui.painter(), name, 14., false))
            .fold(142., f32::max)
            + 68.)
            .min(area.width() - 8.);
        let row_h = ((area.height() - 55.) / items.len() as f32).clamp(30., 38.);
        let height = 46. + items.len() as f32 * row_h + if d.online { 8. } else { 0. };
        let x = if card.right() + width + 16. < area.right() {
            card.right() + 10.
        } else {
            card.left() - width - 10.
        };
        let left = x.clamp(
            area.left() + 4.,
            (area.right() - width - 4.).max(area.left() + 4.),
        );
        let top = (card.center().y - height * 0.5).clamp(
            area.top() + 4.,
            (area.bottom() - height - 4.).max(area.top() + 4.),
        );
        let elapsed = ui.input(|i| (i.time - menu.opened) as f32);
        let progress = if ui.style().animation_time > 0. {
            1. - (1. - (elapsed / 0.135).clamp(0., 1.)).powi(4)
        } else {
            1.
        };
        let box_r = rect(left, top + (1. - progress) * 5., width, height);
        if ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_none_or(|pos| !box_r.contains(pos))
        }) && elapsed > 0.
        {
            self.workspace.menu = None;
            return;
        }
        if progress < 1. {
            ui.ctx().request_repaint();
        }
        let c = ui.painter().clone();
        for i in 1..=10 {
            c.rect_filled(
                box_r
                    .translate(vec2(0., 3. + i as f32 * 0.47))
                    .expand(i as f32),
                11 + i,
                Color32::from_black_alpha(if p.dark { 9 } else { 3 }),
            );
        }
        c.rect_filled(box_r, 12, p.surface);
        text(
            &c,
            box_r.min + vec2(17., 20.),
            Align2::LEFT_CENTER,
            fit(&c, &d.name, font(13., true), width - 34.),
            13.,
            true,
            p.muted,
        );
        let step =
            ui.input(|i| i.key_pressed(Key::ArrowDown) as i32 - i.key_pressed(Key::ArrowUp) as i32);
        let len = items.len();
        let changed = menu.focus.is_none() || step != 0;
        let current = (menu.focus.unwrap_or(0) as i32 + step).rem_euclid(len as i32) as usize;
        menu.focus = Some(current);
        self.workspace.menu = Some(menu);
        let mut y = box_r.top() + 38.;
        for (idx, (mark, name, action, tip)) in items.into_iter().enumerate() {
            let disconnect = action == "disconnect";
            if disconnect {
                c.hline(
                    left + 13. ..=left + width - 13.,
                    y + 3.,
                    Stroke::new(1_f32, p.border),
                );
                y += 8.;
            }
            let row = rect(left + 7., y, width - 14., row_h);
            let mut resp = target(
                ui,
                row,
                ("card-action", &d.id, action),
                name,
                true,
                Sense::click(),
            );
            if changed && idx == current {
                resp.request_focus();
            }
            if !tip.is_empty() {
                resp = resp.on_hover_text(tip);
            }
            let hot = resp.hovered() || resp.has_focus();
            if resp.has_focus() {
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        resp.id,
                        EventFilter {
                            vertical_arrows: true,
                            horizontal_arrows: true,
                            ..Default::default()
                        },
                    )
                });
            }
            let color = if disconnect {
                p.red
            } else if hot {
                p.blue
            } else {
                p.ink
            };
            if hot {
                c.rect_filled(
                    row,
                    8,
                    if disconnect {
                        tint(p.surface, p.red, 0.09)
                    } else {
                        p.wash
                    },
                );
            }
            icon(&c, mark, row.left_center() + vec2(19., 0.), 17., color);
            text(
                &c,
                row.left_center() + vec2(37., 0.),
                Align2::LEFT_CENTER,
                name,
                14.,
                false,
                color,
            );
            if resp.clicked() {
                match action {
                    "details" => self.navigate(Panel::Device(d.id.clone()), s),
                    "view" => {
                        if let Some(session) = preview {
                            self.navigate(Panel::Peer(session), s);
                        }
                    }
                    _ => self.device_action(ui, d, action),
                }
                break;
            }
            y += row_h;
        }
    }
}
