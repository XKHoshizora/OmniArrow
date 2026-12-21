use super::*;

mod actions;
mod links;
mod navigation;
mod space;
pub(super) use navigation::Workspace;

// Leave the middle of the actual picture untouched. Only the caption needs a
// gradient, especially for near-black video posters and white editor windows.
fn caption_shade(c: &Painter, face: Rect, height: f32) {
    let mut mesh = Mesh::default();
    for (i, (dy, alpha)) in [(height, 0), (height * 0.68, 157), (0., 214)]
        .into_iter()
        .enumerate()
    {
        let y = face.bottom() - dy.min(face.height());
        for x in [face.left(), face.right()] {
            mesh.colored_vertex(pos2(x, y), Color32::from_black_alpha(alpha));
        }
        if i > 0 {
            let n = 2 * i as u32;
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n, n - 1, n + 1);
        }
    }
    c.add(Shape::mesh(mesh));
}

impl Window {
    pub(super) fn main_view(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let full = ui.max_rect();
        let (w, h) = (full.width(), full.height());
        let header = chrome::header_height(h);
        let footer = 48.;
        let panel = (w * 0.305).clamp(300., 364.);
        let split = w - panel;
        let canvas = rect(0., header, split, h - header - footer);
        self.header(ui, rect(0., 0., w, header), s, p);
        self.board(ui, canvas, s, p);
        self.controls(ui, rect(split, header, panel, canvas.height()), s, p);
        self.footer(ui, rect(0., h - footer, w, footer), s, p);
        if self.panel != Panel::Main {
            return;
        }
        let msg = if !self.error.is_empty() {
            Some((&self.error, true))
        } else if !s.problem.is_empty() {
            Some((&s.problem, true))
        } else {
            self.notice
                .as_ref()
                .filter(|(_, until)| *until > ui.input(|i| i.time))
                .map(|(t, _)| (t, false))
        };
        if let Some((msg, warning)) = msg {
            let col = if warning { p.red } else { p.ink };
            let galley = ui
                .painter()
                .layout(msg.clone(), font(14., false), col, split - 105.);
            let box_r = Rect::from_min_size(
                pos2(
                    20.,
                    canvas.bottom()
                        - galley.size().y
                        - if s.role == "receiver" { 45. } else { 98. },
                ),
                vec2(galley.size().x + 66., galley.size().y + 26.),
            );
            ui.painter().rect_filled(box_r, 10, p.surface);
            outline(ui.painter(), box_r, 10, tint(col, p.surface, 0.66));
            ui.painter().galley(box_r.min + vec2(14., 13.), galley, col);
            if button(
                ui,
                Rect::from_center_size(box_r.right_center() - vec2(21., 0.), Vec2::splat(30.)),
                "",
                Some(Glyph::Cross),
                Kind::Quiet,
                true,
                p,
            )
            .on_hover_text(tr!(dismiss_alert))
            .clicked()
            {
                self.simple("clear");
                self.notice = None;
            }
        }
    }

    fn header(&mut self, ui: &mut Ui, r: Rect, s: &Snapshot, p: Palette) {
        let canvas = ui.painter();
        canvas.rect_filled(r, 0, p.surface);
        canvas.hline(
            r.x_range(),
            r.bottom() - 0.5,
            Stroke::new(1.0_f32, p.border),
        );
        let (cx, cy) = (chrome::brand_center(ui.ctx()), r.center().y);
        if let Some(mark) = ui
            .ctx()
            .data(|d| d.get_temp::<TextureHandle>(Id::new("brand")))
        {
            canvas.image(
                mark.id(),
                Rect::from_center_size(pos2(cx, cy), Vec2::splat(35.)),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                Color32::WHITE,
            );
        }
        let brand = text(
            canvas,
            pos2(cx + 23., cy - 1.),
            Align2::LEFT_CENTER,
            "Omni Arrow",
            22.,
            true,
            p.ink,
        );
        let sep = brand.right() + 22.;
        canvas.vline(sep, cy - 10. ..=cy + 10., Stroke::new(1.0_f32, p.border));
        let is_host = s.role == "host";
        let label = if self.busy.is_some() {
            tr!(stopping)
        } else if s.role == "idle" {
            tr!(idle)
        } else if s.host_paused {
            tr!(host_paused)
        } else if s.reconnecting {
            tr!(reconnecting)
        } else if !s.ready {
            tr!(connecting)
        } else if is_host && !s.devices.iter().any(|d| d.online) {
            tr!(waiting)
        } else if is_host {
            tr!(sharing)
        } else {
            tr!(linked)
        };
        let dot = if s.ready {
            p.green
        } else if s.role == "idle" {
            p.muted
        } else {
            p.blue
        };
        canvas.circle_filled(pos2(sep + 23., cy), 4., dot);
        text(
            canvas,
            pos2(sep + 36., cy),
            Align2::LEFT_CENTER,
            label,
            14.,
            false,
            if s.ready { p.green } else { p.muted },
        );
        let right = self.window_chrome(ui, r, s.role == "idle", p);
        let y = cy - 19.;
        let update = self.pending_version().map(|v| tr!(update_notice, v));
        if button(
            ui,
            rect(right - 38., y, 38., 38.),
            "",
            Some(Glyph::Settings),
            Kind::Quiet,
            true,
            p,
        )
        .on_hover_text(update.as_deref().unwrap_or(tr!(settings)))
        .clicked()
        {
            self.navigate(Panel::Settings, s);
            if update.is_some() {
                self.settings_page = SettingsPage::Updates;
            }
        }
        if update.is_some() {
            ui.painter()
                .circle_filled(pos2(right - 8., y + 8.), 5., p.surface);
            ui.painter()
                .circle_filled(pos2(right - 8., y + 8.), 3.5, p.blue);
        }
        let idle = s.role == "idle";
        if idle
            && button(
                ui,
                rect(right - 294., y, 115., 38.),
                tr!(join),
                Some(Glyph::Link),
                Kind::Line,
                true,
                p,
            )
            .clicked()
        {
            self.navigate(Panel::Join, s);
        }
        let first = idle && s.devices.is_empty();
        let title = if first {
            tr!(add)
        } else if idle {
            tr!(start)
        } else if is_host {
            tr!(stop)
        } else if s.reconnecting {
            tr!(cancel_retry)
        } else {
            tr!(disconnect)
        };
        if button(
            ui,
            rect(right - 168., y, 116., 38.),
            title,
            Some(if first {
                Glyph::Plus
            } else if idle {
                Glyph::Play
            } else {
                Glyph::Stop
            }),
            if idle { Kind::Solid } else { Kind::Line },
            self.busy.is_none(),
            p,
        )
        .clicked()
        {
            if first {
                self.side.clear();
                self.navigate(Panel::Add, s);
            } else if idle {
                self.simple("refresh");
                if let Some(addr) = self.app.recent_host() {
                    #[cfg(target_os = "macos")]
                    if !permissions::can_host() {
                        self.navigate(Panel::Host, s);
                        return;
                    }
                    self.address = addr.clone();
                    self.command(Command {
                        action: "host".into(),
                        addr,
                        ..Default::default()
                    });
                } else {
                    self.navigate(Panel::Host, s);
                }
            } else {
                self.simple("stop");
            }
        }
    }

    fn board(&mut self, ui: &mut Ui, r: Rect, s: &Snapshot, p: Palette) {
        let recv = s.role == "receiver";
        let canvas = ui.painter().with_clip_rect(r);
        let dots = canvas.add(Shape::Noop);
        let title = if recv { tr!(connection) } else { tr!(layout) };
        text(
            &canvas,
            r.min + vec2(28., 32.),
            Align2::LEFT_CENTER,
            title,
            20.,
            true,
            p.ink,
        );
        if !recv && s.positions != crate::layout::aligned(&s.devices) {
            let x = r.left() + measure(&canvas, title, 20., true) + 49.;
            let reset = Rect::from_center_size(pos2(x, r.top() + 32.), Vec2::splat(30.));
            let response = target(
                ui,
                reset,
                "reset-layout",
                tr!(reset_layout),
                true,
                Sense::click(),
            )
            .on_hover_text(tr!(reset_layout));
            if response.hovered() || response.has_focus() {
                canvas.rect_filled(reset, 7, p.wash);
            }
            icon(&canvas, Glyph::Layout, reset.center(), 18., p.blue);
            if response.clicked() {
                self.workspace.reset();
                self.simple("resetLayout");
            }
        }
        let add = !recv && (s.role != "idle" || !s.devices.is_empty());
        if !recv && !add {
            let hint = tr!(toolbar_guide);
            let b = rect(
                r.left() + 23.,
                r.top() + 47.,
                measure(&canvas, hint, 13., true) + 30.,
                26.,
            );
            let link = target(ui, b, "guide-start", hint, true, Sense::click())
                .on_hover_text(tr!(empty_hint));
            if link.hovered() || link.has_focus() {
                canvas.rect_filled(b, 6, p.wash);
            }
            icon(
                &canvas,
                Glyph::Info,
                b.left_center() + vec2(12., 0.),
                15.,
                p.blue,
            );
            text(
                &canvas,
                b.left_center() + vec2(25., 0.),
                Align2::LEFT_CENTER,
                hint,
                13.,
                true,
                p.blue,
            );
            if link.clicked() {
                self.navigate(Panel::Welcome, s);
            }
        } else {
            let sub = if recv && s.reconnecting {
                tr!(waiting_locally)
            } else if recv && !s.ready {
                tr!(connecting)
            } else if recv && s.receiver_offset.is_none() {
                tr!(layout_unavailable)
            } else if recv && s.receiver_paused {
                tr!(controls_paused)
            } else if recv {
                tr!(linked_hint)
            } else if s.devices.is_empty() {
                tr!(add_hint)
            } else {
                tr!(canvas_hint)
            };
            let width = r.width() - if add { 310. } else { 177. };
            let tip = text(
                &canvas,
                r.min + vec2(28., 60.),
                Align2::LEFT_CENTER,
                fit(
                    &canvas,
                    if sub == tr!(canvas_hint) && measure(&canvas, sub, 13., false) > width {
                        tr!(canvas_short)
                    } else {
                        sub
                    },
                    font(13., false),
                    width,
                ),
                13.,
                false,
                p.muted,
            );
            ui.interact(tip, ui.id().with("layout-hint"), Sense::hover())
                .on_hover_text(sub);
        }
        if button(
            ui,
            rect(
                r.right() - if add { 274. } else { 149. },
                r.top() + 22.,
                122.,
                36.,
            ),
            tr!(previews),
            Some(Glyph::Monitor),
            Kind::Line,
            true,
            p,
        )
        .on_hover_text(tr!(preview_requests))
        .clicked()
        {
            self.navigate(Panel::Views, s);
        }
        if !recv
            && (s.role != "idle" || !s.devices.is_empty())
            && button(
                ui,
                rect(r.right() - 140., r.top() + 22., 113., 36.),
                tr!(add),
                Some(Glyph::Plus),
                Kind::Line,
                true,
                p,
            )
            .clicked()
        {
            self.side.clear();
            self.navigate(Panel::Add, s);
        }
        let mut top = r.top() + 77.;
        // The device list never changes which way an invitation goes. An
        // incoming request stays visible without stealing keyboard focus.
        let peers = self.app.previews.all();
        let first = peers
            .iter()
            .filter(|v| v.session != 0)
            .filter_map(|peer| {
                let info = peer.info();
                let rank = match info.exchange {
                    Exchange::Incoming(_) => 0,
                    Exchange::Outgoing(_) => 1,
                    Exchange::Active(_) => 2,
                    Exchange::Idle => return None,
                };
                Some((rank, peer, info))
            })
            .min_by_key(|x| x.0);
        if let Some((_, peer, info)) = first {
            let name = fit(
                &canvas,
                &peer.device.name,
                font(14., true),
                (r.width() - 317.).max(84.),
            );
            let (caption, btn) = match info.exchange {
                Exchange::Incoming(v) if v.mutual => {
                    (tr!(incoming_mutual, name, v.mode.label()), tr!(open_invite))
                }
                Exchange::Incoming(v) => {
                    (tr!(incoming_view, name, v.mode.label()), tr!(open_invite))
                }
                Exchange::Outgoing(v) => {
                    (tr!(outgoing_view, name, v.mode.label()), tr!(cancel_invite))
                }
                Exchange::Active(v) if v.mutual => {
                    (tr!(mutual_now, name, v.mode.label()), tr!(end_mutual))
                }
                Exchange::Active(v) if info.grant != Mode::Static => {
                    (tr!(sending_to, name, v.mode.label()), tr!(stop_sending))
                }
                Exchange::Active(v) => (tr!(viewing_from, name, v.mode.label()), tr!(stop_viewing)),
                Exchange::Idle => unreachable!(),
            };
            let caption = if let Some(problem) = info.problem
                && matches!(info.exchange, Exchange::Active(_))
            {
                format!("{name} · {problem}")
            } else {
                caption
            };
            let stripe = rect(r.left() + 23., top, r.width() - 46., 46.);
            // Keep "Stop sharing" reachable even while macOS needs permission.
            // Reserve space for the translated labels before fitting the status.
            let stop_width = (measure(&canvas, btn, 14., true) + 22.).max(97.);
            let stop = Rect::from_center_size(
                stripe.right_center() - vec2(stop_width / 2. + 9., 0.),
                vec2(stop_width, 32.),
            );
            #[cfg(target_os = "macos")]
            let help = info.permission.map(|mode| {
                let w = measure(&canvas, tr!(permit_help), 14., true) + 24.;
                (mode, rect(stop.left() - w - 6., stop.top(), w, 32.))
            });
            #[cfg(target_os = "macos")]
            let buttons_left = help.map_or(stop.left(), |(_, r)| r.left());
            #[cfg(not(target_os = "macos"))]
            let buttons_left = stop.left();
            // Keep the peer and direction available even if the painted title
            // must be shortened in a narrow window.
            ui.interact(
                Rect::from_min_max(stripe.min, pos2(buttons_left - 5., stripe.bottom())),
                ui.id().with("view-status"),
                Sense::hover(),
            )
            .on_hover_text(&caption)
            .widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, &caption));
            let incoming = matches!(info.exchange, Exchange::Incoming(_));
            let active = matches!(info.exchange, Exchange::Active(_));
            let accent = if active && info.problem.is_some() {
                p.red
            } else if active {
                p.green
            } else {
                p.blue
            };
            canvas.rect_filled(stripe, 11, tint(p.surface, accent, 0.07));
            outline(&canvas, stripe, 11, tint(p.surface, accent, 0.24));
            icon(
                &canvas,
                if active && info.problem.is_some() {
                    Glyph::Warning
                } else if active {
                    Glyph::Checks
                } else {
                    Glyph::Monitor
                },
                stripe.left_center() + vec2(23., 0.),
                19.,
                accent,
            );
            text(
                &canvas,
                stripe.left_center() + vec2(43., 0.),
                Align2::LEFT_CENTER,
                fit(
                    &canvas,
                    &caption,
                    font(14., true),
                    buttons_left - stripe.left() - 51.,
                ),
                14.,
                true,
                p.ink,
            );
            #[cfg(target_os = "macos")]
            if let Some((mode, r)) = help
                && button(ui, r, tr!(permit_help), None, Kind::Solid, true, p).clicked()
            {
                self.begin_confirmation(Panel::Permission(peer.session, mode));
                return;
            }
            if button(
                ui,
                stop,
                btn,
                None,
                if incoming { Kind::Solid } else { Kind::Line },
                true,
                p,
            )
            .clicked()
            {
                if let Exchange::Incoming(v) = info.exchange {
                    self.begin_confirmation(Panel::Reply(peer.session, v));
                } else if let Some(v) = info.exchange.invite() {
                    self.stop_view(peer, v);
                }
            }
            top += 50.;
        }
        let area = rect(r.left() + 16., top, r.width() - 32., r.bottom() - top - 15.);
        let mid = area.center();
        let links = links::Links {
            canvas: &canvas,
            palette: p,
            animate: self.panel == Panel::Main
                && !self.background.get()
                && self.workspace.menu.is_none(),
        };
        if recv {
            canvas.set(dots, Workspace::grid(r, p, r.min + vec2(14., 14.), 1.));
            if let Some(d) = &s.controller {
                let [controller, own] = links::receiver(area, s.receiver_offset);
                if let Some(peer) = peers.iter().find(|v| v.session != 0 && v.device.id == d.id) {
                    let response = target(
                        ui,
                        controller,
                        "controller-picture",
                        tr!(host_preview),
                        true,
                        Sense::click(),
                    );
                    if response.clicked() {
                        self.navigate(Panel::Peer(peer.session), s)
                    }
                    if response.hovered() {
                        outline(&canvas, controller.expand(3.), 12, p.blue);
                    }
                }
                let mut local_target = own;
                if own.height() >= 100. && !s.addresses.is_empty() {
                    local_target.max.y -= 32.;
                }
                let root = target(
                    ui,
                    local_target,
                    "receiver-local",
                    tr!(local_preview),
                    true,
                    Sense::click(),
                );
                if root.clicked() {
                    self.navigate(Panel::Views, s)
                }
                if root.hovered() {
                    outline(&canvas, own.expand(3.), 12, p.blue);
                }
                if let Some(offset) = s.receiver_offset {
                    let origin = crate::layout::Position::default();
                    let side = origin.direction(offset);
                    let a = links::edge(controller, side, &d.os);
                    let b = links::inward(own, side, &s.local.os);
                    let cable = links::Cable::new(a, b, matches!(side, "left" | "right"));
                    if !s.receiver_paused {
                        links.between(cable, d, &s.local, s, false);
                    } else {
                        cable.inactive(&canvas, p);
                    }
                }
                self.screen(ui, controller, d, s, p);
                if s.receiver_offset.is_none() || s.receiver_paused {
                    links.at_peer(s, &d.id, controller);
                }
                self.screen(ui, own, &s.local, s, p);
            } else {
                self.screen(
                    ui,
                    Rect::from_center_size(mid, vec2(228., 144.)),
                    &s.local,
                    s,
                    p,
                );
                text(
                    &canvas,
                    mid + vec2(0., 121.),
                    Align2::CENTER_CENTER,
                    if s.host_paused {
                        tr!(wait_resume)
                    } else if s.reconnecting {
                        tr!(wait_network)
                    } else {
                        tr!(waiting_host)
                    },
                    15.,
                    false,
                    p.muted,
                );
            }
            return;
        }
        let (origin, scale) = ui
            .scope(|ui| {
                ui.set_clip_rect(ui.clip_rect().intersect(area));
                let clipped = ui.painter().clone();
                let links = links::Links {
                    canvas: &clipped,
                    ..links
                };
                self.edit_layout(ui, area, s, &links)
            })
            .inner;
        canvas.set(dots, Workspace::grid(r, p, origin, scale));
    }

    fn edit_layout(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        s: &Snapshot,
        links: &links::Links<'_>,
    ) -> (Pos2, f32) {
        let canvas = links.canvas;
        let p = links.palette;
        let mut space = space::Space::fit(navigation::viewport(area), &s.positions);
        let interactive = self.panel == Panel::Main;
        let panning =
            self.workspace
                .prepare(ui, area, s, &mut space, self.drag.is_some(), interactive);
        let available = interactive && !panning && self.workspace.menu.is_none();
        let home = s.positions[LOCAL];
        let screens: Vec<_> = std::iter::once(&s.local)
            .chain(&s.devices)
            .map(|d| {
                let at = s.positions[&d.id];
                (d, at, space.screen(&d.id, at, home))
            })
            .collect();
        let active = self.drag.clone();
        let pointer = ui.input(|i| i.pointer.interact_pos());
        #[cfg(feature = "ui-preview")]
        let (active, pointer) = if preview::sample_drag(ui.ctx())
            && let Some(pos) = s.positions.get("demo1")
        {
            (Some(("demo1".into(), Vec2::ZERO)), Some(space.at(*pos)))
        } else {
            (active, pointer)
        };
        let mut landing = None;
        if let Some((id, offset)) = &active
            && let Some(pt) = pointer
            && area.contains(pt)
        {
            let mut raw = space.position_at(pt - *offset);
            // The exposed + targets remain convenient drop targets as well.
            if id != LOCAL {
                for slot in &space.base.slots {
                    let radius = (space.base.radius * space.scale).max(17.);
                    let center = space.plus(home, slot);
                    let add = Rect::from_center_size(center, Vec2::splat(2. * radius));
                    if center.distance(pt) <= radius + 6.
                        && area.contains_rect(add.expand(3.))
                        && !screens[1..].iter().any(|(_, p, r)| {
                            p.overlaps(home.step(slot.side)) || r.expand(9.).intersects(add)
                        })
                    {
                        raw = home.step(slot.side);
                    }
                }
            }
            landing = Some((raw, crate::layout::place(&s.positions, id, raw)));
        }
        let proposed = landing.as_ref().and_then(|(_, m)| m.as_ref());
        let placed = proposed.unwrap_or(&s.positions);
        let preview = |d: &Device| space.screen(&d.id, placed[&d.id], placed[LOCAL]);
        let dragging = |d: &Device| active.as_ref().is_some_and(|(id, _)| *id == d.id);
        let routes = s.connections(placed);
        for link in &routes {
            let (Some(a), Some(b)) = (device(s, &link.a), device(s, &link.b)) else {
                continue;
            };
            let marked = dragging(a) || dragging(b);
            if marked && proposed.is_none() {
                continue;
            }
            let live = s.accepts_input(&a.id) && s.accepts_input(&b.id);
            let hint = marked.then_some((canvas, if live { p.blue } else { p.muted }));
            let (start, end) = space::ports((preview(a), &a.os), (preview(b), &b.os), link, hint);
            if !area.intersects(Rect::from_two_pos(start, end).expand(12.)) {
                continue;
            }
            let cable = links::Cable::new(start, end, matches!(link.side, "left" | "right"));
            if !live {
                cable.inactive(canvas, p);
            } else {
                let draw = links::Links {
                    animate: links.animate && (active.is_none() || marked),
                    ..*links
                };
                draw.between(cable, a, b, s, marked);
            }
        }
        let local = screens[0].2;
        if active.is_none() {
            let radius = (space.base.radius * space.scale).max(17.);
            for slot in &space.base.slots {
                let side = slot.side;
                let center = space.plus(home, slot);
                let add = Rect::from_center_size(center, Vec2::splat(2. * radius));
                if routes
                    .iter()
                    .any(|l| (l.a == LOCAL || l.b == LOCAL) && l.other(LOCAL).1 == side)
                    || !area.contains_rect(add.expand(3.))
                    || screens[1..].iter().any(|(_, point, r)| {
                        point.overlaps(home.step(side)) || r.expand(9.).intersects(add)
                    })
                {
                    continue;
                }
                let start = links::edge(local, side, &s.local.os);
                links::dashed(
                    canvas,
                    start,
                    center + (start - center).normalized() * radius,
                    p,
                );
                let name = tr!(place_device, direction(side));
                let response = target(ui, add.expand(4.), side, &name, true, Sense::click())
                    .on_hover_text(name);
                let t = ui.ctx().animate_bool_with_time(
                    response.id,
                    response.hovered() || response.has_focus(),
                    ui.style().animation_time,
                );
                let ring = tint(tint(p.border, p.muted, 0.21), p.blue, t);
                canvas.circle_filled(center, radius + t * 1.2, tint(p.surface, p.wash, t));
                canvas.circle_stroke(center, radius + t * 1.2, Stroke::new(1.3_f32, ring));
                icon(canvas, Glyph::Plus, center, 22., tint(p.muted, p.blue, t));
                if available && response.clicked() {
                    self.side = side.into();
                    self.navigate(Panel::Add, s);
                }
            }
        }
        for &(d, _, r) in &screens {
            if dragging(d) {
                continue;
            }
            let mut hit = r;
            if d.id == LOCAL && hit.height() >= 100. && !s.addresses.is_empty() {
                hit.max.y -= 32.;
            }
            let name = if d.id == LOCAL {
                tr!(local_preview)
            } else {
                &d.name
            };
            let response = target(
                ui,
                hit,
                ("device", &d.id),
                name,
                true,
                Sense::click_and_drag(),
            )
            .on_hover_cursor(CursorIcon::Grab)
            .on_hover_text(if d.id == LOCAL {
                tr!(drag_tip, d.name, d.w, d.h)
            } else {
                format!("{} · {} × {}\n{}", d.name, d.w, d.h, tr!(canvas_keys))
            });
            if available && response.drag_started_by(PointerButton::Primary) {
                let offset =
                    ui.input(|i| i.pointer.press_origin()).unwrap_or(r.center()) - r.center();
                self.workspace.freeze(&space);
                self.drag = Some((d.id.clone(), offset));
                ui.ctx().request_repaint();
            }
            if available && active.is_none() && (response.clicked() || response.secondary_clicked())
            {
                if d.id == LOCAL {
                    self.navigate(Panel::Views, s);
                } else {
                    self.workspace.menu = Some(actions::Menu {
                        id: d.id.clone(),
                        opened: ui.input(|i| i.time),
                        focus: None,
                    });
                    ui.ctx().request_repaint();
                }
            }
            if available && active.is_none() && response.has_focus() && !response.clicked() {
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        response.id,
                        EventFilter {
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            ..Default::default()
                        },
                    )
                });
                let delta = ui.input_mut(|i| {
                    let step = if i.modifiers.shift { 250 } else { 50 };
                    let m = i.modifiers;
                    let x = i.consume_key(m, Key::ArrowRight) as i32
                        - i.consume_key(m, Key::ArrowLeft) as i32;
                    let y = i.consume_key(m, Key::ArrowDown) as i32
                        - i.consume_key(m, Key::ArrowUp) as i32;
                    (x * step, y * step)
                });
                if delta != (0, 0) {
                    let at = s.positions[&d.id];
                    let point = crate::layout::Position {
                        x: at.x + delta.0,
                        y: at.y + delta.1,
                    };
                    if point.valid()
                        && !s
                            .positions
                            .iter()
                            .any(|(id, &other)| id != &d.id && point.overlaps(other))
                    {
                        self.workspace.freeze(&space);
                        self.command(Command {
                            action: "nudge".into(),
                            id: d.id.clone(),
                            position: Some(point),
                            ..Default::default()
                        });
                    }
                }
            }
            let screen = preview(d);
            self.screen(ui, screen, d, s, p);
            if active.is_none()
                && s.traffic.contains_key(&d.id)
                && (!s.accepts_input(&d.id)
                    || !routes.iter().any(|link| {
                        (link.a == LOCAL && link.b == d.id) || (link.b == LOCAL && link.a == d.id)
                    }))
            {
                links.at_peer(s, &d.id, screen);
            }
            if s.paused.contains(&d.id) && active.is_none() {
                self.card_resume(ui, d, screen, p, available);
            }
            if let Some((id, when)) = &self.workspace.landed
                && *id == d.id
                && ui.style().animation_time > 0.
            {
                let t = ui.input(|i| ((i.time - *when) / 0.24).clamp(0., 1.)) as f32;
                if t < 1. {
                    outline(
                        canvas,
                        screen.expand(3. + 4. * t),
                        13,
                        tint(p.blue, p.bg, t),
                    );
                    ui.ctx().request_repaint();
                }
            }
            if (response.hovered() || response.has_focus()) && active.is_none() {
                outline(canvas, screen.expand(3.), 12, p.blue);
            }
        }
        if let Some((id, offset)) = active {
            let cancel = !interactive || ui.input(|i| i.key_pressed(Key::Escape) || !i.focused);
            ui.ctx().set_cursor_icon(if proposed.is_some() {
                CursorIcon::Grabbing
            } else {
                CursorIcon::NotAllowed
            });
            if let (Some(pt), Some(d)) = (pointer, device(s, &id)) {
                let r = if proposed.is_some() {
                    preview(d)
                } else {
                    preview(d).translate(pt - offset - preview(d).center())
                };
                outline(
                    canvas,
                    r.expand(4.),
                    13,
                    if proposed.is_some() { p.blue } else { p.red },
                );
                self.screen(ui, r, d, s, p);
                let hint = if let Some(new) = proposed {
                    s.positions
                        .iter()
                        .any(|(k, &at)| k != &id && at == new[&id])
                        .then_some(tr!(canvas_exchange))
                } else {
                    Some(tr!(canvas_invalid))
                };
                if let Some(label) = hint {
                    let w = measure(canvas, label, 13., true) + 26.;
                    let badge = Rect::from_center_size(
                        area.shrink2(vec2(w * 0.5 + 3., 17.))
                            .clamp(r.center_top() - vec2(0., 24.)),
                        vec2(w, 30.),
                    );
                    canvas.rect_filled(badge, 9, p.surface);
                    text(
                        canvas,
                        badge.center(),
                        Align2::CENTER_CENTER,
                        label,
                        13.,
                        true,
                        if proposed.is_some() { p.blue } else { p.red },
                    );
                }
                if !cancel
                    && ui.input(|i| i.pointer.primary_released())
                    && let Some((raw, next)) = landing
                    && next.as_ref().is_some_and(|m| *m != s.positions)
                    && self.command(Command {
                        action: "layout".into(),
                        id: id.clone(),
                        position: Some(raw),
                        ..Default::default()
                    })
                {
                    self.workspace.landed = Some((id, ui.input(|i| i.time)));
                }
            }
            if cancel || !ui.input(|i| i.pointer.primary_down()) {
                self.drag = None;
                ui.ctx().request_repaint();
            }
        }
        if !panning {
            self.tools(ui, area, s, &space, p);
            self.card_menu(ui, area, s, &space, p);
        }
        (space.origin, space.scale)
    }

    fn screen(&mut self, ui: &mut Ui, r: Rect, d: &Device, s: &Snapshot, p: Palette) {
        let miniature = r.height() < 64. || r.width() < 110.;
        let main = d.id == LOCAL;
        let live = main || d.online || s.role == "receiver" && s.ready;
        let mini = r.height() < 88.;
        let tiny = r.height() < 72.;
        let kind = if main {
            0
        } else if live && d.os == "macOS" {
            3
        } else if live {
            1
        } else {
            2
        };
        let c = ui.painter();
        let base = if p.dark { hex(0x8c9aad) } else { hex(0xadb7c8) };
        if !mini {
            let center = r.center_bottom();
            if d.os == "macOS" {
                c.rect_filled(
                    rect(r.left() - 7., r.bottom() - 1., r.width() + 14., 5.),
                    3,
                    base,
                );
            } else {
                c.rect_filled(
                    rect(
                        center.x - r.width() * 0.075,
                        center.y - 2.,
                        r.width() * 0.15,
                        15.,
                    ),
                    1,
                    base,
                );
                c.rect_filled(
                    rect(
                        center.x - r.width() * 0.18,
                        center.y + 11.,
                        r.width() * 0.36,
                        4.,
                    ),
                    2,
                    base,
                );
            }
        }
        if r.height() < 10. || r.width() < 12. {
            ui.painter()
                .rect_filled(r, 2, if main { p.blue } else { p.muted });
            return;
        }
        let rad = if miniature {
            6
        } else if main {
            12
        } else {
            9
        };
        let border = if miniature {
            2.
        } else if main {
            5.
        } else {
            4.
        };
        for i in (1..=7).rev() {
            let soft = r.translate(vec2(0., i as f32 * 0.8)).expand(i as f32 * 0.9);
            c.rect_filled(
                soft,
                rad + i,
                Color32::from_black_alpha(if p.dark { 6 } else { 3 }),
            );
        }
        c.rect_filled(r, rad, hex(0x192339));
        outline(c, r, rad, tint(base, p.ink, 0.34));
        let face = r.shrink(border);
        let texture = self.wallpaper[kind].get_or_init(|| {
            ui.ctx().load_texture(
                format!("wallpaper-{kind}"),
                wallpaper(kind),
                TextureOptions::LINEAR,
            )
        });
        let picture = self.pictures.get(&d.id);
        let placeholder = if picture.is_none() && (main || live) {
            self.app
                .previews
                .all()
                .into_iter()
                .find(|peer| peer.device.id == d.id)
                .and_then(|peer| peer.info().placeholder)
        } else {
            None
        };
        let texture = picture.map_or(texture, |(_, handle, _)| handle);
        if self.drag.is_none() {
            let what = picture.map_or_else(
                || placeholder.unwrap_or(tr!(default_image)),
                |(_, _, mode)| mode.label(),
            );
            ui.interact(face, ui.id().with(("image", &d.id)), Sense::hover())
                .widget_info(|| {
                    WidgetInfo::labeled(
                        WidgetType::Label,
                        true,
                        tr!(
                            screen_kind,
                            what,
                            if main { tr!(local) } else { d.name.as_str() }
                        ),
                    )
                });
        }
        Image::new((texture.id(), face.size()))
            .corner_radius(rad - 4)
            .paint_at(ui, face);
        if !main
            && ui.is_rect_visible(face)
            && let Some((frame, _, _)) = picture
        {
            self.app.previews.drawn(&d.id, frame);
        }
        let center = face.center();
        let white = Color32::WHITE;
        let preview = picture.is_some();
        if !main
            && s.role != "receiver"
            && s.paused.contains(&d.id)
            && (r.height() < 94. || r.width() < 110.)
            && r.width() >= 70.
            && r.height() >= 52.
        {
            c.rect_filled(
                face,
                5,
                Color32::from_black_alpha(if preview { 148 } else { 47 }),
            );
            let size = if face.width() < 108. { 11. } else { 13. };
            text(
                c,
                center - vec2(0., 12.),
                Align2::CENTER_CENTER,
                fit(c, &d.name, font(size, true), face.width() - 8.),
                size,
                true,
                white,
            );
            return;
        }
        if miniature {
            if preview {
                c.rect_filled(face, 4, Color32::from_black_alpha(132));
            }
            if face.width() > 25. && face.height() >= 15. {
                let size = if face.width() < 82. { 11. } else { 12. };
                text(
                    c,
                    center,
                    Align2::CENTER_CENTER,
                    fit(c, &d.name, font(size, true), face.width() - 6.),
                    size,
                    true,
                    white,
                );
                if face.height() >= 34. && (s.focus.mouse == d.id || s.focus.keyboard == d.id) {
                    c.rect_filled(
                        Rect::from_center_size(face.center_top() + vec2(0., 4.), vec2(15., 2.)),
                        1,
                        white,
                    );
                }
            }
            return;
        }
        let glass = Color32::from_black_alpha(161);
        if preview {
            caption_shade(
                c,
                face,
                if tiny {
                    35.
                } else if main {
                    71.
                } else {
                    58.
                },
            );
        }
        if !tiny {
            let at = if preview {
                pos2(face.left() + 14., face.top() + 15.)
            } else {
                pos2(face.left() + 12., face.top() + 13.)
            };
            let known = s.role != "receiver" || s.receiver_offset.is_some();
            let inputs = if !known {
                0
            } else {
                (s.focus.mouse == d.id) as usize + (s.focus.keyboard == d.id) as usize
            };
            let reserve = if s.role != "receiver" && s.paused.contains(&d.id) {
                let full = measure(c, tr!(resume_input), 12., true) + 38.;
                if r.width() >= full + 70. && r.height() >= 97. {
                    full + 6.
                } else {
                    32.
                }
            } else {
                0.
            };
            let available = (face.width() - inputs as f32 * 23. - 35. - reserve).max(0.);
            if main {
                let label = if let Some((_, _, mode)) = picture {
                    tr!(
                        local_kind,
                        if *mode == Mode::Live {
                            tr!(live)
                        } else {
                            tr!(wall)
                        }
                    )
                } else {
                    placeholder
                        .map_or_else(|| tr!(local).to_owned(), |reason| tr!(local_reason, reason))
                };
                let size = if measure(c, &label, 12., true) <= available {
                    12.
                } else {
                    10.5
                };
                let caption = fit(c, &label, font(size, true), available);
                let tag = rect(
                    face.left() + 6.,
                    face.top() + 5.,
                    measure(c, &caption, size, true) + 15.,
                    21.,
                );
                c.rect_filled(
                    tag,
                    6,
                    if preview {
                        glass
                    } else {
                        Color32::from_white_alpha(37)
                    },
                );
                text(
                    c,
                    tag.center(),
                    Align2::CENTER_CENTER,
                    caption,
                    size,
                    true,
                    white,
                );
            } else {
                let label = if s.role != "receiver" && s.paused.contains(&d.id) {
                    tr!(paused_input)
                } else if let Some((_, _, mode)) = picture {
                    if *mode == Mode::Live {
                        tr!(live)
                    } else {
                        tr!(wall)
                    }
                } else if live {
                    placeholder.unwrap_or(tr!(online))
                } else {
                    tr!(offline)
                };
                let label =
                    if label == tr!(paused_input) && measure(c, label, 11., false) > available {
                        tr!(canvas_paused)
                    } else {
                        label
                    };
                let caption = fit(c, label, font(11., false), available);
                if preview {
                    c.rect_filled(
                        rect(
                            at.x - 8.,
                            at.y - 10.,
                            measure(c, &caption, 11., false) + 25.,
                            20.,
                        ),
                        6,
                        glass,
                    );
                }
                c.circle_filled(
                    at + vec2(1., 0.),
                    3.5,
                    if live { hex(0x84ffcd) } else { hex(0xd0d9e9) },
                );
                text(
                    c,
                    at + vec2(10., 0.),
                    Align2::LEFT_CENTER,
                    caption,
                    11.,
                    false,
                    white,
                );
            }
            let mut x = face.right() - 17.;
            let cy = face.top() + if preview { 15. } else { 18. };
            if preview && known {
                let count = inputs;
                if count > 0 {
                    let width = count as f32 * 23. + 1.;
                    c.rect_filled(
                        rect(face.right() - 5. - width, cy - 10., width, 21.),
                        6,
                        glass,
                    );
                }
            }
            for (show, g) in [
                (s.focus.keyboard == d.id, Glyph::Keyboard),
                (s.focus.mouse == d.id, Glyph::Mouse),
            ] {
                if show && known {
                    icon(c, g, pos2(x, cy), 16., white);
                    x -= 23.;
                }
            }
        }
        let size = if preview && main {
            16.
        } else if preview && !mini {
            14.
        } else if main && r.width() > 210. {
            20.
        } else if mini {
            14.
        } else {
            16.
        };
        let title = fit(c, &d.name, font(size, true), face.width() - 20.);
        let line = if main || r.width() > 165. {
            format!("{}  ·  {} × {}", d.os, d.w, d.h)
        } else {
            d.os.clone()
        };
        let address = if main && r.height() >= 100. {
            if s.role == "host" {
                Some(&s.address)
            } else if s.role == "idle" && s.addresses.contains(&self.address) {
                Some(&self.address)
            } else {
                s.addresses.first()
            }
        } else {
            None
        };
        let ty = if preview {
            face.bottom()
                - if tiny {
                    14.
                } else if main {
                    41.
                } else {
                    32.
                }
        } else if address.is_some() {
            center.y - 12.
        } else if tiny {
            center.y - 9.
        } else if mini {
            center.y + 2.
        } else {
            center.y - 3.
        };
        let caption_x = if preview { face.left() + 10. } else { center.x };
        let anchor = if preview {
            Align2::LEFT_CENTER
        } else {
            Align2::CENTER_CENTER
        };
        text(c, pos2(caption_x, ty), anchor, title, size, true, white);
        let has_address = address.is_some();
        let mut line_width = face.width() - 20.;
        if let Some(ip) = address {
            let copied = self
                .notice
                .as_ref()
                .is_some_and(|(t, end)| t == tr!(copied_local) && ui.input(|i| i.time) < *end);
            let display = if copied { tr!(copied) } else { ip.as_str() };
            let w = c
                .layout_no_wrap(display.into(), font(12., false), white)
                .size()
                .x;
            let pos = if preview {
                line_width -= w + 40.;
                pos2(face.right() - 26. - w / 2., face.bottom() - 17.)
            } else {
                pos2(center.x, ty + if r.height() < 115. { 41. } else { 44. })
            };
            let bar = Rect::from_center_size(pos, vec2(w + 40., 22.));
            let c = c.clone();
            let resp = target(ui, bar, "copy-local", tr!(copy_local), true, Sense::click())
                .on_hover_text(tr!(copy_local));
            c.rect_filled(
                bar,
                11,
                if preview {
                    Color32::from_white_alpha(if resp.hovered() { 69 } else { 34 })
                } else {
                    Color32::from_black_alpha(if resp.hovered() { 132 } else { 74 })
                },
            );
            text(
                &c,
                pos - vec2(10., 0.),
                Align2::CENTER_CENTER,
                display,
                12.,
                false,
                white,
            );
            icon(
                &c,
                if copied { Glyph::Check } else { Glyph::Copy },
                pos + vec2(w / 2. + 3., 0.),
                13.,
                white,
            );
            if resp.clicked() && self.workspace.menu.is_none() && self.drag.is_none() {
                ui.ctx().copy_text(ip.clone());
                self.toast(ui.ctx(), tr!(copied_local));
            }
        }
        let c = ui.painter();
        if preview {
            if !tiny && line_width >= 42. {
                let line = if c
                    .layout_no_wrap(line.clone(), font(11.5, false), white)
                    .size()
                    .x
                    <= line_width
                {
                    line
                } else {
                    d.os.clone()
                };
                let y = face.bottom() - if main { 17. } else { 13. };
                text(
                    c,
                    pos2(caption_x, y),
                    anchor,
                    fit(c, &line, font(11.5, false), line_width),
                    11.5,
                    false,
                    white,
                );
            }
        } else {
            let offset = if has_address {
                22.
            } else if main {
                26.
            } else {
                19.
            };
            text(
                c,
                pos2(center.x, ty + offset),
                anchor,
                if measure(c, &line, if main { 13. } else { 11.5 }, false) <= line_width {
                    line
                } else {
                    d.os.clone()
                },
                if main { 13. } else { 11.5 },
                false,
                white,
            );
        }
    }
}
