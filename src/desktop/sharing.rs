//! The board reserves a single row for sharing, regardless of peer count.
//! Keep the grant, the request and the recipient of each action explicit.
use super::*;
use crate::preview::Info;

struct ViewRow<'a> {
    peer: &'a Peer,
    info: Info,
    invite: Invite,
}

impl ViewRow<'_> {
    fn incoming(&self) -> bool {
        matches!(self.info.exchange, Exchange::Incoming(_))
    }
    fn active(&self) -> bool {
        matches!(self.info.exchange, Exchange::Active(_))
    }
    fn sends(&self) -> bool {
        self.info.grant != Mode::Static
    }
    fn problem(&self) -> Option<&'static str> {
        self.info.problem.filter(|_| self.active())
    }
    fn action(&self) -> &'static str {
        match self.info.exchange {
            Exchange::Incoming(_) => tr!(open_invite),
            Exchange::Outgoing(_) => tr!(cancel_invite),
            _ if self.invite.mutual => tr!(end_mutual),
            _ if self.sends() => tr!(stop_sending),
            _ => tr!(stop_viewing),
        }
    }
    fn caption(&self, name: &str) -> String {
        if let Some(problem) = self.problem() {
            return format!("{name} · {problem}");
        }
        let mode = self.invite.mode.label();
        match self.info.exchange {
            Exchange::Incoming(v) if v.mutual => tr!(incoming_mutual, name, mode),
            Exchange::Incoming(_) => tr!(incoming_view, name, mode),
            Exchange::Outgoing(_) => tr!(outgoing_view, name, mode),
            _ if self.invite.mutual => tr!(mutual_now, name, mode),
            _ if self.sends() => tr!(sending_to, name, mode),
            _ => tr!(viewing_from, name, mode),
        }
    }
    fn detail(&self) -> String {
        if let Some(problem) = self.problem() {
            return problem.into();
        }
        let kind = match self.info.exchange {
            Exchange::Incoming(v) if v.mutual => tr!(wants_mutual),
            Exchange::Incoming(_) => tr!(wants_yours),
            Exchange::Outgoing(_) => tr!(view_pending),
            _ if self.invite.mutual => tr!(viewing_both),
            _ if self.sends() => tr!(view_sending),
            _ => tr!(view_receiving),
        };
        format!("{kind} · {}", self.invite.mode.label())
    }
}

fn rows(peers: &[Arc<Peer>]) -> Vec<ViewRow<'_>> {
    let mut rows = peers
        .iter()
        .filter(|peer| peer.session != 0)
        .filter_map(|peer| {
            let info = peer.info();
            #[cfg(feature = "ui-preview")]
            let info = preview::sample_info(peer, info);
            Some(ViewRow {
                peer,
                invite: info.exchange.invite()?,
                info,
            })
        })
        .collect::<Vec<_>>();
    // A status change must not move a button under the pointer.
    rows.sort_by_key(|row| row.peer.session);
    rows
}

fn summary(rows: &[ViewRow<'_>], short: bool) -> String {
    let first = &rows[0];
    if rows.len() == 1 {
        return first.caption(&first.peer.device.name);
    }
    let invites = rows.iter().filter(|r| r.incoming()).count();
    let problems = rows.iter().filter(|r| r.problem().is_some()).count();
    let uniform = rows
        .iter()
        .all(|r| r.active() && r.invite.mutual && r.invite.mode == first.invite.mode);
    if uniform && problems == 0 {
        return if !short {
            tr!(mutual_count, rows.len(), first.invite.mode.label())
        } else if first.invite.mode == Mode::Live {
            tr!(view_live_total, rows.len())
        } else {
            tr!(view_wall_total, rows.len())
        };
    }
    if problems == 0 && rows.iter().all(|row| row.active() && !row.sends()) {
        return tr!(view_receiving_count, rows.len());
    }
    if rows
        .iter()
        .all(|row| matches!(row.info.exchange, Exchange::Outgoing(_)))
    {
        return format!("{} · {}", tr!(view_total, rows.len()), tr!(view_pending));
    }
    let mut parts = vec![if short {
        tr!(view_total, rows.len())
    } else {
        tr!(view_count, rows.len())
    }];
    if invites > 0 {
        parts.push(if invites == 1 {
            tr!(view_one_invite).into()
        } else {
            tr!(view_invites_count, invites)
        });
    }
    if problems > 0 {
        parts.push(tr!(view_problems_count, problems));
    }
    let grants = rows.iter().filter(|r| r.active() && r.sends()).count();
    if grants > 0 && (!short || parts.len() == 1) {
        parts.push(tr!(view_grants_count, grants));
    }
    parts.join(" · ")
}

impl Window {
    fn view_action(&mut self, row: &ViewRow<'_>) {
        if row.incoming() {
            self.begin_confirmation(Panel::Reply(row.peer.session, row.invite));
        } else {
            self.stop_view(row.peer, row.invite);
        }
    }

    pub(super) fn sharing_strip(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        peers: &[Arc<Peer>],
        s: &Snapshot,
        p: Palette,
    ) -> f32 {
        let rows = rows(peers);
        let Some(first) = rows.first() else {
            return 0.;
        };
        if !r.is_finite() || r.width() < 180. {
            return 0.;
        }
        let multiple = rows.len() > 1;
        let issue = rows.iter().any(|row| row.problem().is_some());
        let invited = rows.iter().any(ViewRow::incoming);
        let (accent, glyph) = if issue {
            (p.red, Glyph::Warning)
        } else if invited || !rows.iter().any(ViewRow::active) {
            (p.blue, Glyph::Monitor)
        } else {
            (p.green, Glyph::Checks)
        };
        let c = ui.painter().clone();
        c.rect_filled(r, 10, tint(p.surface, accent, 0.07));
        outline(&c, r, 10, tint(p.surface, accent, 0.22));

        let action = if multiple {
            rows.iter()
                .any(ViewRow::sends)
                .then_some(tr!(stop_all_sends))
        } else {
            Some(first.action())
        };
        let mut right = r.right();
        if let Some(label) = action {
            let width = (measure(&c, label, 14., true) + if multiple { 46. } else { 22. })
                .min(r.width() - 67.);
            let b = rect(right - width - 5., r.top() + 4., width, r.height() - 8.);
            right = b.left() - 4.;
            let id = (!multiple).then_some((first.peer.session, first.invite.id));
            let res = ui
                .push_id(("strip-action", id), |ui| {
                    button(
                        ui,
                        b,
                        label,
                        multiple.then_some(Glyph::Stop),
                        if !multiple && invited {
                            Kind::Solid
                        } else {
                            Kind::Line
                        },
                        true,
                        p,
                    )
                })
                .inner;
            if multiple {
                if res.on_hover_text(tr!(stop_all_tip)).clicked() {
                    self.requested_views.clear();
                    if let Err(err) = self.app.stop_connected_sends() {
                        self.error = err.to_string();
                    }
                }
            } else if res.clicked() {
                self.view_action(first);
            }
        }
        #[cfg(target_os = "macos")]
        if !multiple && let Some(mode) = first.info.permission {
            let w = measure(&c, tr!(permit_help), 14., true) + 22.;
            if right - r.left() > w + 62. {
                let help = rect(right - w - 2., r.top() + 4., w, r.height() - 8.);
                right = help.left() - 4.;
                if button(ui, help, tr!(permit_help), None, Kind::Solid, true, p).clicked() {
                    self.begin_confirmation(Panel::Permission(first.peer.session, mode));
                }
            }
        }
        let area = Rect::from_min_max(r.min, pos2(right, r.bottom())).shrink(3.);
        let full = summary(&rows, false);
        let title = format!("{full} · {}", tr!(manage_views));
        let manage = button_response(ui, area, "manage-sharing", &title, true, Sense::click())
            .on_hover_text(&title);
        if manage.hovered() || manage.has_focus() {
            c.rect_filled(area, 7, tint(p.surface, accent, 0.12));
            if manage.has_focus() {
                outline(&c, area, 7, accent);
            }
        }
        icon(&c, glyph, area.left_center() + vec2(16., 0.), 17., accent);
        let space = area.width() - 57.;
        let caption = if measure(&c, &full, 13., true) <= space {
            full
        } else if multiple {
            summary(&rows, true)
        } else {
            let fixed = measure(&c, &first.caption(""), 13., true);
            first.caption(&fit(
                &c,
                &first.peer.device.name,
                font(13., true),
                (space - fixed).max(32.),
            ))
        };
        let name = text(
            &c,
            area.left_center() + vec2(32., 0.),
            Align2::LEFT_CENTER,
            fit(&c, &caption, font(13., true), space),
            13.,
            true,
            p.ink,
        );
        icon(
            &c,
            Glyph::Next,
            name.right_center() + vec2(12., 0.),
            15.,
            accent,
        );
        if manage.clicked() {
            self.navigate(Panel::Sharing, s);
        }
        r.height() + 6.
    }

    pub(super) fn manage_views(&mut self, ui: &mut Ui, p: Palette) {
        let peers = self.app.previews.all();
        let rows = rows(&peers);
        if rows.is_empty() {
            self.dismiss();
            return;
        }
        for (i, row) in rows.iter().enumerate() {
            if i != 0 {
                ui.separator();
            }
            let id = row.peer.session;
            ui.push_id((id, row.invite.id), |ui| {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 54.), Sense::hover());
                let label = row.action();
                let w = (measure(ui.painter(), label, 14., true) + 24.).max(96.);
                let b = Rect::from_center_size(r.right_center() - vec2(w / 2., 0.), vec2(w, 34.));
                let c = ui.painter();
                let glyph = if row.invite.mode == Mode::Live {
                    Glyph::Monitor
                } else {
                    Glyph::Wallpaper
                };
                let origin = r.left_center() + vec2(46., 0.);
                let width = b.left() - origin.x - 12.;
                let name = &row.peer.device.name;
                let detail = row.detail();
                let mark =
                    Rect::from_center_size(r.left_center() + vec2(18., 0.), Vec2::splat(36.));
                c.rect_filled(mark, 9, p.wash);
                icon(c, glyph, mark.center(), 19., p.blue);
                text(
                    c,
                    origin - vec2(0., 11.),
                    Align2::LEFT_CENTER,
                    fit(c, name, font(14., true), width),
                    14.,
                    true,
                    p.ink,
                );
                text(
                    c,
                    origin + vec2(0., 11.),
                    Align2::LEFT_CENTER,
                    fit(c, &detail, font(13., false), width),
                    13.,
                    false,
                    if row.problem().is_some() {
                        p.red
                    } else {
                        p.muted
                    },
                );
                let area = Rect::from_min_max(r.min, pos2(b.left() - 6., r.bottom()));
                ui.interact(area, ui.id().with("details"), Sense::hover())
                    .on_hover_text(row.caption(name));
                if button(
                    ui,
                    b,
                    label,
                    None,
                    if row.incoming() {
                        Kind::Solid
                    } else {
                        Kind::Line
                    },
                    true,
                    p,
                )
                .clicked()
                {
                    self.view_action(row);
                }
                #[cfg(target_os = "macos")]
                if let Some(mode) = row.info.permission
                    && dialogs::action(ui, tr!(permit_help), Some(Glyph::Help), Kind::Line, true, p)
                {
                    self.begin_confirmation(Panel::Permission(id, mode));
                }
            });
        }
    }
}
