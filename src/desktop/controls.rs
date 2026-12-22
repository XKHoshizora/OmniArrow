use super::*;

impl Window {
    pub(super) fn controls(&mut self, ui: &mut Ui, r: Rect, s: &Snapshot, p: Palette) {
        let receiver = s.role == "receiver";
        let active = s.role == "host" && s.ready;
        let canvas = ui.painter().clone();
        canvas.rect_filled(r, 0, p.surface);
        canvas.vline(r.left(), r.y_range(), Stroke::new(1.0_f32, p.border));
        let left = r.left() + 23.;
        let width = r.width() - 46.;
        let mut y = r.top() + 31.;
        text(
            &canvas,
            pos2(left, y),
            Align2::LEFT_CENTER,
            if receiver { tr!(receiver) } else { tr!(inputs) },
            17.,
            true,
            p.ink,
        );
        if receiver {
            let name = if s.reconnecting {
                tr!(saved_host)
            } else {
                s.controller
                    .as_ref()
                    .map_or(tr!(host_confirmation), |v| v.name.as_str())
            };
            text(
                &canvas,
                pos2(left, y + 48.),
                Align2::LEFT_CENTER,
                fit(&canvas, name, font(19., true), width),
                19.,
                true,
                p.ink,
            );
            text(
                &canvas,
                pos2(left, y + 78.),
                Align2::LEFT_CENTER,
                &s.address,
                15.,
                false,
                p.muted,
            );
            canvas.hline(
                left..=left + width,
                y + 109.,
                Stroke::new(1.0_f32, p.border),
            );
            if s.ready
                && s.receiver_offset.is_some()
                && let Some(host) = &s.controller
            {
                let owner = |id: &str| {
                    if id == LOCAL {
                        tr!(local)
                    } else if id == host.id {
                        host.name.as_str()
                    } else {
                        tr!(other_device)
                    }
                };
                for (glyph, description, value) in [
                    (Glyph::Mouse, tr!(mouse), owner(&s.focus.mouse)),
                    (Glyph::Keyboard, tr!(keyboard), owner(&s.focus.keyboard)),
                    (
                        Glyph::Sync,
                        tr!(receiver_mode),
                        if s.focus.split {
                            tr!(keyboard_pinned)
                        } else {
                            match s.mode {
                                Follow::Smart => tr!(smart),
                                Follow::Click => tr!(click),
                                Follow::Always => tr!(always),
                            }
                        },
                    ),
                ] {
                    let at = pos2(left + 10., y + 140.);
                    icon(&canvas, glyph, at, 17., p.muted);
                    let title = text(
                        &canvas,
                        at + vec2(19., 0.),
                        Align2::LEFT_CENTER,
                        description,
                        14.,
                        false,
                        p.muted,
                    );
                    let room = (left + width - title.right() - 10.).max(48.);
                    let value_rect = text(
                        &canvas,
                        pos2(left + width, at.y),
                        Align2::RIGHT_CENTER,
                        fit(&canvas, value, font(14., true), room),
                        14.,
                        true,
                        p.ink,
                    );
                    ui.interact(
                        value_rect,
                        ui.id().with(("receiver-owner", description)),
                        Sense::hover(),
                    )
                    .on_hover_text(value);
                    y += 39.;
                }
                y += 13.;
            }
            let msg = if s.receiver_paused {
                tr!(controls_paused)
            } else if s.ready {
                tr!(receiver_info)
            } else if s.reconnecting {
                tr!(wait_resume_help)
            } else {
                tr!(receiver_check)
            };
            let galley = canvas.layout(msg.into(), font(15., false), p.muted, width);
            canvas.galley(pos2(left, y + 133.), galley, p.muted);
            return;
        }
        let compact = r.height() < 516.;
        let row = if compact { 44. } else { 51. };
        y += if compact { 14. } else { 20. };
        for (which, label, id, mark) in [
            ("mouse", tr!(mouse), s.focus.mouse.as_str(), Glyph::Mouse),
            (
                "keyboard",
                tr!(keyboard),
                s.focus.keyboard.as_str(),
                Glyph::Keyboard,
            ),
        ] {
            let row_rect = rect(left - 6., y, width + 12., row);
            let name = if id == LOCAL {
                tr!(local)
            } else {
                device(s, id).map_or(tr!(not_connected), |d| d.name.as_str())
            };
            let can = active
                && s.devices
                    .iter()
                    .any(|d| d.online && !s.paused.contains(&d.id));
            let res = target(
                ui,
                row_rect,
                which,
                &tr!(select_target, label, name),
                can,
                Sense::click(),
            );
            let cy = row_rect.center().y;
            if res.hovered() && can {
                canvas.rect_filled(row_rect, 8, p.bg);
            }
            icon(&canvas, mark, pos2(left + 11., cy), 20., p.ink);
            text(
                &canvas,
                pos2(left + 32., cy),
                Align2::LEFT_CENTER,
                label,
                15.,
                false,
                p.ink,
            );
            let pinned = which == "keyboard" && s.focus.split;
            let color = if pinned || id != LOCAL {
                p.blue
            } else {
                p.muted
            };
            let at = pos2(r.right() - 47., cy);
            let result = text(
                &canvas,
                at,
                Align2::RIGHT_CENTER,
                fit(&canvas, name, font(14., false), width - 121.),
                14.,
                false,
                color,
            );
            if pinned {
                icon(
                    &canvas,
                    Glyph::Pin,
                    result.left_center() - vec2(11., 0.),
                    14.,
                    p.blue,
                );
            }
            icon(
                &canvas,
                Glyph::Down,
                pos2(r.right() - 30., cy),
                15.,
                if can { p.muted } else { p.grid },
            );
            if res.clicked() && can {
                self.navigate(Panel::Target(which), s);
            }
            res.on_hover_text(if can { name } else { tr!(target_hint) });
            y += row;
        }
        y += if compact { 6. } else { 14. };
        canvas.hline(left..=left + width, y, Stroke::new(1.0_f32, p.border));
        y += if compact { 25. } else { 34. };
        text(
            &canvas,
            pos2(left, y),
            Align2::LEFT_CENTER,
            tr!(follow),
            if s.focus.split && measure(&canvas, tr!(follow), 17., true) > width - 98. {
                15.
            } else {
                17.
            },
            true,
            p.ink,
        );
        if s.focus.split {
            let b = rect(r.right() - 118., y - 16., 98., 32.);
            if button(ui, b, tr!(unpin), Some(Glyph::Pin), Kind::Quiet, true, p).clicked() {
                self.simple("split");
            }
        } else if button(
            ui,
            rect(r.right() - 49., y - 15., 30., 30.),
            "",
            Some(Glyph::Help),
            Kind::Quiet,
            true,
            p,
        )
        .on_hover_text(tr!(learn_modes))
        .clicked()
        {
            self.navigate(Panel::Guide, s);
        }
        y += if compact { 24. } else { 33. };
        let gap = if compact { 5. } else { 9. };
        let hh = ((r.bottom() - y - 2. * gap - 17.) / 3.).clamp(63., 88.);
        for (mode, title, tip, glyph, detail) in [
            (
                Follow::Smart,
                tr!(smart),
                tr!(smart_tip),
                Glyph::Pointer,
                tr!(smart_explain),
            ),
            (
                Follow::Click,
                tr!(click),
                tr!(click_tip),
                Glyph::Click,
                tr!(click_explain),
            ),
            (
                Follow::Always,
                tr!(always),
                tr!(always_tip),
                Glyph::Sync,
                tr!(always_explain),
            ),
        ] {
            let item = rect(left - 5., y, width + 10., hh);
            let res = target(ui, item, title, title, true, Sense::click()).on_hover_text(detail);
            let chosen = s.mode == mode;
            res.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, chosen, title));
            let t = ui
                .ctx()
                .animate_bool_responsive(res.id.with("active"), chosen);
            let q = if chosen { p.blue } else { p.ink };
            let bg = tint(if res.hovered() { p.bg } else { p.surface }, p.wash, t);
            canvas.rect_filled(item, 12, bg);
            if chosen {
                outline(&canvas, item, 12, tint(p.blue, p.surface, 0.54));
            }
            let cy = item.center().y;
            icon(
                &canvas,
                glyph,
                pos2(item.left() + 24., cy - 9.),
                20.,
                if chosen { p.blue } else { p.muted },
            );
            text(
                &canvas,
                pos2(item.left() + 44., cy - 11.),
                Align2::LEFT_CENTER,
                title,
                15.,
                true,
                q,
            );
            text(
                &canvas,
                pos2(item.left() + 44., cy + 13.),
                Align2::LEFT_CENTER,
                tip,
                13.,
                false,
                p.muted,
            );
            let dot = pos2(item.right() - 22., cy - 9.);
            canvas.circle_stroke(
                dot,
                7.,
                Stroke::new(
                    1.4f32,
                    if chosen {
                        p.blue
                    } else {
                        tint(p.muted, p.surface, 0.49)
                    },
                ),
            );
            if chosen {
                canvas.circle_filled(dot, 4., p.blue);
            }
            if res.clicked()
                && self.command(Command {
                    action: "mode".into(),
                    mode: Some(mode),
                    ..Default::default()
                })
                && s.focus.split
            {
                self.toast(ui.ctx(), tr!(pinned_hint));
            }
            y += hh + gap;
        }
    }

    pub(super) fn footer(&mut self, ui: &mut Ui, r: Rect, s: &Snapshot, p: Palette) {
        let c = ui.painter().clone();
        let y = r.center().y;
        c.rect_filled(r, 0, p.surface);
        c.hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0_f32, p.border));
        let connected = s.ready && (s.role == "receiver" || s.devices.iter().any(|d| d.online));
        let col = if connected { p.green } else { p.muted };
        icon(
            &c,
            if connected {
                Glyph::Shield
            } else {
                Glyph::Lock
            },
            pos2(33., y),
            16.,
            col,
        );
        let t = text(
            &c,
            pos2(49., y),
            Align2::LEFT_CENTER,
            if connected {
                tr!(hybrid)
            } else {
                tr!(lan_only)
            },
            13.,
            false,
            col,
        );
        if connected {
            let hint = tr!(security_tip);
            let encryption = Rect::from_min_max(pos2(21., y - 14.), pos2(t.right() + 6., y + 14.));
            if target(
                ui,
                encryption,
                "encryption",
                tr!(security),
                true,
                Sense::click(),
            )
            .on_hover_text(hint)
            .clicked()
            {
                self.navigate(Panel::Settings, s);
                self.settings_page = SettingsPage::Network;
            }
        }
        let left = t.right() + 18.;
        c.vline(left, y - 7. ..=y + 7., Stroke::new(1.0_f32, p.border));
        let net = if s.role == "receiver" {
            tr!(host_addr, s.address)
        } else if s.role == "host" {
            s.address.clone()
        } else if s.addresses.len() > 1 {
            tr!(address_count, s.addresses.len())
        } else {
            s.addresses
                .first()
                .cloned()
                .unwrap_or_else(|| tr!(no_address).into())
        };
        icon(&c, Glyph::Network, pos2(left + 24., y), 16., p.muted);
        let net_r = text(
            &c,
            pos2(left + 40., y),
            Align2::LEFT_CENTER,
            net,
            13.,
            false,
            p.muted,
        );
        if target(
            ui,
            net_r.expand(5.),
            "network",
            tr!(show_addresses),
            true,
            Sense::click(),
        )
        .on_hover_text(tr!(show_local))
        .clicked()
        {
            self.navigate(Panel::Settings, s);
            self.settings_page = SettingsPage::Network;
        }
        if s.role == "receiver" {
            return;
        }
        let enabled = s.ready && s.role == "host";
        let mut x = r.right() - 22.;
        for (key, desc, action) in [
            ("F12", tr!(return_home), "home"),
            (
                "F11",
                if s.focus.split { tr!(unpin) } else { tr!(pin) },
                "split",
            ),
        ] {
            let width = measure(&c, desc, 13., false) + 53.;
            let b = rect(x - width, y - 16., width, 32.);
            let res = target(ui, b, key, desc, enabled, Sense::click());
            let highlight = s.focus.split && key == "F11";
            let col = if highlight || enabled && res.hovered() {
                p.blue
            } else {
                p.muted
            };
            let mark = rect(b.left() + 6., y - 11., 35., 22.);
            c.rect_filled(mark, 5, if highlight { p.wash } else { p.bg });
            outline(&c, mark, 5, p.border);
            text(
                &c,
                mark.center(),
                Align2::CENTER_CENTER,
                key,
                12.,
                true,
                col,
            );
            text(
                &c,
                pos2(mark.right() + 8., y),
                Align2::LEFT_CENTER,
                desc,
                13.,
                false,
                col,
            );
            if res.clicked() && enabled {
                self.command(Command {
                    action: action.into(),
                    split: !s.focus.split,
                    ..Default::default()
                });
            }
            if !enabled {
                res.on_hover_text(tr!(when_host));
            }
            x = b.left() - 11.;
        }
        #[cfg(windows)]
        if enabled && x - net_r.right() >= 46. {
            use crate::router::relay::Mode;
            let (label, hint) = match self.app.compatibility() {
                Mode::Active => (tr!(compat_active), tr!(compat_on)),
                Mode::Suggested => (tr!(compat_suggest), tr!(compat_hint)),
                Mode::Failed => (tr!(compat_standard), tr!(compat_failed)),
                _ => return,
            };
            let full = measure(&c, label, 13., true) + 42.;
            let width = if full <= x - net_r.right() - 16. {
                full
            } else {
                30.
            };
            let pill = rect(net_r.right() + 16., y - 14., width, 28.);
            let res = target(ui, pill, "input-compatibility", label, true, Sense::click());
            c.rect_filled(
                pill,
                14,
                if res.hovered() {
                    tint(p.wash, p.blue, 0.12)
                } else {
                    p.wash
                },
            );
            icon(
                &c,
                Glyph::Mouse,
                pill.left_center() + vec2(15., 0.),
                16.,
                p.blue,
            );
            if width == full {
                text(
                    &c,
                    pill.left_center() + vec2(29., 0.),
                    Align2::LEFT_CENTER,
                    label,
                    13.,
                    true,
                    p.blue,
                );
            }
            if res.on_hover_text(hint).clicked() {
                self.navigate(Panel::Settings, s);
                self.settings_page = SettingsPage::General;
            }
        }
    }
}
