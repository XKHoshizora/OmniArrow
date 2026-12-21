//! Actions stay local to the selected card. Ending a session and forgetting
//! an identity are intentionally on different surfaces.
use super::*;

#[derive(Clone)]
pub(super) struct Menu {
    pub id: String,
    pub opened: f64,
    pub keyboard: bool,
    // Keep the action identity through focus changes and device reconnects.
    pub selected: Option<&'static str>,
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
        // Resolve the complete menu before painting. A stationary pointer must
        // not undo a keyboard move, nor should Enter invoke a different row.
        // Capture activation before a row can consume it through egui's
        // previous-frame focus. Opening the menu must not activate item one.
        let activate = menu.selected.is_some()
            && ui.input_mut(|i| {
                let repeat = i.events.iter().any(|e| {
                    matches!(
                        e,
                        Event::Key {
                            key: Key::Enter | Key::Space,
                            repeat: true,
                            ..
                        }
                    )
                });
                let pressed = i.consume_key(Modifiers::NONE, Key::Enter)
                    || i.consume_key(Modifiers::NONE, Key::Space);
                pressed && !repeat
            });
        let mut rows = Vec::with_capacity(items.len());
        let mut y = box_r.top() + 38.;
        for &(_, name, action, _) in &items {
            if action == "disconnect" {
                c.hline(
                    left + 13. ..=left + width - 13.,
                    y + 3.,
                    Stroke::new(1_f32, p.border),
                );
                y += 8.;
            }
            let row = rect(left + 7., y, width - 14., row_h);
            rows.push(button_response(
                ui,
                row,
                ("card-action", &d.id, action),
                name,
                true,
                Sense::click(),
            ));
            y += row_h;
        }
        let len = rows.len();
        let focused = items.iter().position(|item| Some(item.2) == menu.selected);
        let hovered = rows.iter().position(Response::hovered);
        let (movement, next, previous) = ui.input(|i| {
            let tab = i.key_pressed(Key::Tab);
            (
                i.pointer.delta() != Vec2::ZERO || i.pointer.any_pressed(),
                i.key_pressed(Key::ArrowDown) || (tab && !i.modifiers.shift),
                i.key_pressed(Key::ArrowUp) || (tab && i.modifiers.shift),
            )
        });
        let current = if next || previous {
            menu.keyboard = true;
            Some(if next {
                focused.map_or(0, |i| (i + 1) % len)
            } else {
                focused.map_or(len - 1, |i| (i + len - 1) % len)
            })
        } else if !menu.keyboard || movement {
            menu.keyboard = false;
            hovered
        } else {
            Some(focused.unwrap_or(0))
        };
        let keyboard = menu.keyboard;
        menu.selected = current.map(|idx| items[idx].2);
        self.workspace.menu = Some(menu);
        for (idx, (resp, (mark, name, action, tip))) in rows.into_iter().zip(items).enumerate() {
            let row = resp.rect;
            let disconnect = action == "disconnect";
            let hot = Some(idx) == current;
            if hot {
                if !resp.has_focus() {
                    resp.request_focus();
                }
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        resp.id,
                        EventFilter {
                            tab: true,
                            vertical_arrows: true,
                            horizontal_arrows: true,
                            ..Default::default()
                        },
                    )
                });
            } else if resp.has_focus() {
                resp.surrender_focus();
            }
            let color = if disconnect {
                p.red
            } else if hot {
                p.blue
            } else {
                p.ink
            };
            if hot {
                // No dead gaps in hit testing. The painted surface is inset
                // on both sides so the focus stroke cannot touch its neighbour.
                let fill = row.shrink2(vec2(1., 2.));
                c.rect_filled(
                    fill,
                    8,
                    if disconnect {
                        tint(p.surface, p.red, 0.09)
                    } else {
                        p.wash
                    },
                );
                if keyboard {
                    outline(&c, fill, 8, color);
                } else if !tip.is_empty() {
                    resp.clone().on_hover_text(tip);
                }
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
            if resp.clicked_by(PointerButton::Primary)
                || (hot && (resp.clicked() || (activate && focused == current)))
            {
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
        }
    }
}
