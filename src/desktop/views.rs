use super::{
    dialogs::{action, label, note},
    *,
};
use crate::preview::{H, W};
use std::sync::atomic::Ordering;

impl Window {
    pub(super) fn pause_views(&mut self) {
        for peer in self.app.previews.all() {
            peer.visible(false);
        }
        self.pictures.clear();
    }
    pub(super) fn refresh_views(&mut self, ctx: &Context) {
        let hidden = self.background.get() || ctx.input(|i| i.viewport().minimized == Some(true));
        if self.panel.confirmation() && hidden {
            self.dismiss()
        }
        #[cfg(target_os = "macos")]
        let managing = matches!(self.panel, Panel::Permission(..));
        #[cfg(not(target_os = "macos"))]
        let managing = false;
        let show = !hidden
            && (managing
                || matches!(
                    self.panel,
                    Panel::Main
                        | Panel::Views
                        | Panel::Sharing
                        | Panel::Peer(_)
                        | Panel::Device(_)
                        | Panel::Target(_)
                ));
        let peers = self.app.previews.all();
        self.requested_views.retain(|session, (expected, auto)| {
            let Some(peer) = peers.iter().find(|peer| peer.session == *session) else {
                return false;
            };
            match peer.info().exchange {
                Exchange::Outgoing(v) if v == *expected => true,
                Exchange::Active(v) if v == *expected => {
                    if let Err(e) = self.app.remember_view(peer, v.mode, *auto) {
                        self.error = e.to_string();
                    }
                    false
                }
                _ => false,
            }
        });
        self.pictures
            .retain(|id, _| peers.iter().any(|p| p.device.id == *id));
        let mirror = show
            .then(|| peers.iter().filter_map(|p| p.mirror()).next())
            .flatten();
        for peer in peers {
            if self.panel == Panel::Main
                && let Some(message) = peer.take_message()
            {
                self.toast(ctx, format!("{} · {message}", peer.device.name));
            }
            let id = &peer.device.id;
            let info = peer.info();
            let reuse = peer.session == 0
                && mirror.as_ref().is_some_and(|(_, mode)| {
                    *mode == info.selected || info.selected == Mode::Static
                });
            let own = peer.visible(show && !reuse);
            let picture = if reuse {
                mirror.clone()
            } else {
                own.map(|frame| (frame, info.selected))
            };
            if show && info.selected != Mode::Static {
                ctx.request_repaint_after(Duration::from_millis(300));
            }
            let Some((frame, mode)) = picture else {
                self.pictures.remove(id);
                continue;
            };
            if self
                .pictures
                .get(id)
                .is_some_and(|(prev, _, _)| Arc::ptr_eq(prev, &frame))
            {
                continue;
            }
            let image = ColorImage::from_rgb([W, H], &frame.rgb());
            let texture = ctx.load_texture("device-preview", image, TextureOptions::LINEAR);
            self.pictures.insert(id.clone(), (frame, texture, mode));
        }
    }

    pub(super) fn end_confirmation(&mut self) {
        #[cfg(target_os = "macos")]
        {
            self.cover = Default::default();
            crate::preview::cancel_wallpaper_request();
        }
        self.app.previews.confirming.store(false, Ordering::Release);
    }
    pub(super) fn begin_confirmation(&mut self, page: Panel) {
        debug_assert!(page.confirmation());
        #[cfg(target_os = "macos")]
        if let Panel::Permission(session, Mode::Wallpaper) = &page {
            let Some((scope, _)) = self.view_peer(*session).and_then(|p| p.cover_scope()) else {
                return;
            };
            self.cover = permissions::CoverDialog::new(scope);
        }
        self.remember_view = false;
        self.app.previews.confirming.store(true, Ordering::Release);
        self.panel = page;
    }
    pub(super) fn stop_view(&mut self, peer: &Peer, v: Invite) {
        self.requested_views.remove(&peer.session);
        peer.end_view(v);
        if let Err(e) = self.app.revoke_view(&peer.device.id) {
            self.error = e.to_string();
        }
    }
    pub(super) fn view_peer(&self, session: u64) -> Option<Arc<Peer>> {
        self.app
            .previews
            .all()
            .into_iter()
            .find(|p| p.session == session)
    }
    fn finish_request(&mut self, ok: bool) {
        self.end_confirmation();
        self.panel = Panel::Main;
        if !ok {
            self.error = tr!(expired_view).into();
        }
    }

    pub(super) fn grant_view(
        &mut self,
        ui: &mut Ui,
        session: u64,
        mode: Mode,
        reply: Option<Invite>,
        p: Palette,
    ) {
        let Some(peer) = self.view_peer(session) else {
            self.finish_request(false);
            return;
        };
        if let Some(invite) = reply
            && peer.info().exchange != Exchange::Incoming(invite)
        {
            self.finish_request(false);
            return;
        }
        let local = session == 0;
        let mutual = reply.is_none_or(|v| v.mutual);
        let name = &peer.device.name;
        let title = if local {
            tr!(preview_only, mode.label())
        } else if !mutual {
            tr!(request_watch, name, mode.label())
        } else if reply.is_some() {
            tr!(request_both, name, mode.label())
        } else {
            tr!(both_with, name, mode.label())
        };
        label(ui, &title, p);
        if local {
            note(ui, tr!(only_local), p);
        } else {
            note(
                ui,
                &tr!(
                    device_id,
                    peer.device.os,
                    peer.device.id.chars().take(12).collect::<String>()
                ),
                p,
            );
            if reply.is_none() && matches!(peer.info().exchange, Exchange::Active(_)) {
                note(ui, tr!(replace_view), p);
            }
            note(
                ui,
                if mutual {
                    tr!(both_consent)
                } else {
                    tr!(send_only)
                },
                p,
            );
        }
        ui.add_space(4.);
        if mode == Mode::Live {
            note(
                ui,
                if cfg!(target_os = "linux") {
                    tr!(live_x11)
                } else {
                    tr!(live_display)
                },
                p,
            );
            if cfg!(target_os = "macos") {
                note(ui, tr!(mac_capture), p);
            }
        } else {
            note(ui, tr!(still_private), p);
        }
        if !local && mutual {
            dialogs::toggle(
                ui,
                tr!(remember_mutual, mode.label()).as_str(),
                &mut self.remember_view,
                p,
            );
            note(
                ui,
                if self.remember_view {
                    tr!(resume_privacy)
                } else {
                    tr!(session_only)
                },
                p,
            );
        } else if !local {
            note(ui, tr!(session_only), p);
        }
        note(ui, tr!(use_local_input), p);
        ui.add_space(5.);
        let ready = !ui.input(|i| {
            i.events.iter().any(|ev| {
                matches!(
                    ev,
                    Event::Key {
                        key: Key::Enter | Key::Space,
                        repeat: true,
                        ..
                    }
                )
            })
        });
        let confirm = match (local, reply, mutual, mode) {
            (true, ..) => tr!(enable_local),
            (_, None, _, Mode::Live) => tr!(invite_screen),
            (_, None, ..) => tr!(invite_wall),
            (_, _, true, Mode::Live) => tr!(accept_screen),
            (_, _, true, _) => tr!(accept_wall),
            (_, _, false, Mode::Live) => tr!(allow_screen),
            _ => tr!(allow_wall),
        };
        if action(ui, confirm, Some(Glyph::Check), Kind::Solid, ready, p) {
            #[cfg(target_os = "macos")]
            if mode == Mode::Live {
                permissions::request_screen_if_needed();
            }
            if local {
                peer.select(mode);
                peer.allow(mode);
                self.dismiss();
            } else {
                // A new decision supersedes any older permission for this peer.
                self.requested_views.remove(&session);
                if let Err(e) = self.app.forget_resume(&peer.device.id) {
                    self.error = e.to_string();
                    return;
                }
                let ok = if let Some(invite) = reply {
                    peer.respond(invite, true)
                } else {
                    peer.request(mode, true)
                };
                if ok
                    && mutual
                    && let Some(v) = peer.info().exchange.invite()
                {
                    self.requested_views
                        .insert(session, (v, self.remember_view));
                }
                self.finish_request(ok);
            }
        } else if action(
            ui,
            if reply.is_some() {
                tr!(decline)
            } else {
                tr!(cancel)
            },
            None,
            Kind::Line,
            true,
            p,
        ) {
            if let Some(invite) = reply {
                peer.respond(invite, false);
            }
            self.dismiss();
        }
    }

    pub(super) fn views(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let mut peers = self.app.previews.all();
        peers.sort_by_key(|v| v.session);
        let Some(me) = peers.first().filter(|v| v.session == 0) else {
            return;
        };
        let selected = me.info().selected;
        label(ui, tr!(preview_here), p);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::hover());
        let width = (r.width() - 16.) / 3.;
        for (i, mode) in [Mode::Static, Mode::Wallpaper, Mode::Live]
            .into_iter()
            .enumerate()
        {
            if button(
                ui,
                rect(r.left() + i as f32 * (width + 8.), r.top(), width, 38.),
                mode.label(),
                None,
                if mode == selected {
                    Kind::Solid
                } else {
                    Kind::Line
                },
                true,
                p,
            )
            .clicked()
                && selected != mode
            {
                if mode == Mode::Static {
                    me.select(mode);
                    me.allow(mode);
                } else {
                    self.begin_confirmation(Panel::Grant(0, mode));
                }
            }
        }
        let mirror = peers.iter().skip(1).any(|v| {
            v.mirror()
                .is_some_and(|(_, mode)| mode == selected || selected == Mode::Static)
        });
        note(
            ui,
            if mirror {
                tr!(restore_local)
            } else if selected == Mode::Static {
                tr!(local_card)
            } else {
                me.info().status
            },
            p,
        );
        #[cfg(target_os = "macos")]
        if let Some(mode) = me
            .info()
            .permission
            .or((selected == Mode::Wallpaper).then_some(Mode::Wallpaper))
        {
            self.permission_link(ui, me.session, mode, p);
        }
        if selected != Mode::Static
            && let Some((_, image, _)) = self.pictures.get(&me.device.id)
        {
            ui.vertical_centered(|ui| {
                ui.add(Image::new((image.id(), vec2(144., 81.))).corner_radius(7));
            });
        }
        ui.add_space(6.);
        ui.separator();
        label(ui, tr!(share_with), p);
        if peers.len() == 1 {
            note(
                ui,
                if s.ready && (s.controller.is_some() || s.devices.iter().any(|d| d.online)) {
                    tr!(upgrade_views)
                } else {
                    tr!(connect_to_view)
                },
                p,
            );
        }
        for peer in &peers[1..] {
            let i = peer.info();
            let caption = match i.exchange {
                Exchange::Incoming(_) => tr!(open_invite),
                Exchange::Outgoing(_) => tr!(await_reply),
                Exchange::Active(v) => v.mode.label(),
                Exchange::Idle => peer.device.os.as_str(),
            };
            let name = fit(
                ui.painter(),
                &peer.device.name,
                font(14., true),
                ui.available_width() - 163.,
            );
            if dialogs::row(
                ui,
                &format!("{name}  ·  {caption}"),
                Glyph::Next,
                matches!(i.exchange, Exchange::Incoming(_)),
                p,
            ) {
                if let Exchange::Incoming(v) = i.exchange {
                    self.begin_confirmation(Panel::Reply(peer.session, v));
                } else {
                    self.navigate(Panel::Peer(peer.session), s)
                }
            }
        }
        ui.add_space(4.);
        if action(ui, tr!(done), None, Kind::Line, true, p) {
            self.dismiss()
        }
    }

    pub(super) fn peer_view(&mut self, ui: &mut Ui, s: &Snapshot, session: u64, p: Palette) {
        let Some(peer) = self.view_peer(session) else {
            self.finish_request(false);
            return;
        };
        let i = peer.info();
        label(
            ui,
            &format!("{}  ·  {}", peer.device.name, peer.device.os),
            p,
        );
        if !peer.device.view_invites {
            note(ui, tr!(upgrade_peer), p);
        } else if let Exchange::Incoming(v) = i.exchange {
            note(
                ui,
                &tr!(
                    wants_to,
                    if v.mutual {
                        tr!(wants_mutual)
                    } else {
                        tr!(wants_yours)
                    },
                    v.mode.label()
                ),
                p,
            );
            if action(
                ui,
                tr!(open_invite),
                Some(Glyph::Monitor),
                Kind::Solid,
                true,
                p,
            ) {
                self.begin_confirmation(Panel::Reply(session, v));
            }
        } else if let Exchange::Outgoing(v) = i.exchange {
            note(ui, &tr!(view_sent, v.mode.label()), p);
            if action(ui, tr!(cancel_invite), None, Kind::Line, true, p) {
                self.stop_view(&peer, v);
                self.dismiss();
            }
        } else {
            if let Exchange::Active(v) = i.exchange {
                let state = if v.mutual {
                    tr!(viewing_both)
                } else if i.grant != Mode::Static {
                    tr!(view_sending)
                } else {
                    tr!(view_receiving)
                };
                label(ui, &format!("{state}{}", v.mode.label()), p);
                if i.selected != Mode::Static {
                    note(ui, &tr!(their_preview, i.status), p);
                }
                if i.grant != Mode::Static {
                    note(ui, &tr!(my_preview, i.sending), p);
                }
                #[cfg(target_os = "macos")]
                if let Some(mode) = i
                    .permission
                    .or((i.grant == Mode::Wallpaper).then_some(Mode::Wallpaper))
                {
                    self.permission_link(ui, session, mode, p);
                }
                if action(ui, tr!(end_view), Some(Glyph::Stop), Kind::Danger, true, p) {
                    self.stop_view(&peer, v);
                    self.dismiss();
                    return;
                }
                ui.separator();
            } else if let Some(message) = peer.take_message() {
                note(ui, message, p);
            }
            if i.exchange == Exchange::Idle
                && let Some(previous) = self.app.continuity().views.get(&peer.device.id)
                && action(
                    ui,
                    &tr!(last_mutual, previous.mode.label()),
                    Some(Glyph::Refresh),
                    Kind::Line,
                    true,
                    p,
                )
            {
                self.begin_confirmation(Panel::Grant(peer.session, previous.mode));
                return;
            }
            let (switch, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::hover());
            ui.painter().rect_filled(switch, 11, p.bg);
            outline(ui.painter(), switch, 11, p.border);
            let width = (switch.width() - 8.) * 0.5;
            for (only, caption, glyph) in [
                (false, tr!(both_ways), Glyph::Sync),
                (true, tr!(one_way), Glyph::Monitor),
            ] {
                let r = rect(
                    switch.left() + 4. + if only { width } else { 0. },
                    switch.top() + 4.,
                    width,
                    34.,
                );
                let selected = only == self.receive_only;
                let response = target(
                    ui,
                    r,
                    ("scope", session, only),
                    caption,
                    true,
                    Sense::click(),
                );
                response.widget_info(|| {
                    WidgetInfo::selected(WidgetType::RadioButton, true, selected, caption)
                });
                let c = ui.painter();
                if selected {
                    c.rect_filled(r, 8, p.surface);
                    outline(c, r, 8, tint(p.border, p.blue, 0.34));
                }
                let ink = if selected || response.hovered() {
                    p.blue
                } else {
                    p.muted
                };
                icon(c, glyph, r.center() - vec2(34., 0.), 17., ink);
                text(
                    c,
                    r.center() + vec2(12., 0.),
                    Align2::CENTER_CENTER,
                    caption,
                    14.,
                    selected,
                    ink,
                );
                if response.clicked() {
                    self.receive_only = only;
                }
            }
            note(
                ui,
                if self.receive_only {
                    tr!(view_only_tip)
                } else {
                    tr!(view_both_tip)
                },
                p,
            );
            for mode in [Mode::Wallpaper, Mode::Live] {
                let current = matches!(i.exchange, Exchange::Active(v)
                    if v.mode == mode && v.mutual != self.receive_only && i.selected == mode);
                let title = match (self.receive_only, mode) {
                    (false, Mode::Live) => tr!(both_live),
                    (false, _) => tr!(both_wall),
                    (true, Mode::Live) => tr!(ask_live),
                    _ => tr!(ask_wall),
                };
                let subtitle = if mode == Mode::Wallpaper {
                    tr!(still_sub)
                } else {
                    tr!(screen_sub)
                };
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 67.), Sense::hover());
                let resp = target(
                    ui,
                    r,
                    ("picture", session, title),
                    title,
                    !current,
                    Sense::click(),
                );
                let hot = !current && (resp.hovered() || resp.has_focus());
                let c = ui.painter();
                c.rect_filled(
                    r,
                    10,
                    if hot {
                        p.wash
                    } else if current {
                        tint(p.surface, p.green, 0.06)
                    } else {
                        p.surface
                    },
                );
                outline(c, r, 10, if hot { p.blue } else { p.border });
                let mark =
                    Rect::from_center_size(r.left_center() + vec2(31., 0.), Vec2::splat(36.));
                c.rect_filled(mark, 9, p.wash);
                icon(
                    c,
                    if mode == Mode::Wallpaper {
                        Glyph::Wallpaper
                    } else {
                        Glyph::Monitor
                    },
                    mark.center(),
                    20.,
                    p.blue,
                );
                text(
                    c,
                    r.left_center() + vec2(62., -11.),
                    Align2::LEFT_CENTER,
                    title,
                    15.,
                    true,
                    p.ink,
                );
                text(
                    c,
                    r.left_center() + vec2(62., 11.),
                    Align2::LEFT_CENTER,
                    subtitle,
                    12.5,
                    false,
                    p.muted,
                );
                icon(
                    c,
                    if current { Glyph::Check } else { Glyph::Next },
                    r.right_center() - vec2(19., 0.),
                    17.,
                    if current { p.green } else { p.muted },
                );
                if !current && resp.clicked() {
                    if self.receive_only {
                        // Switching to receive-only must never re-enable an older
                        // mutual grant on the next connection.
                        self.requested_views.remove(&session);
                        match self.app.forget_resume(&peer.device.id) {
                            Ok(()) => self.finish_request(peer.request(mode, false)),
                            Err(e) => self.error = e.to_string(),
                        }
                    } else {
                        self.begin_confirmation(Panel::Grant(session, mode));
                    }
                }
            }
        }
        if let Some(d) = device(s, &peer.device.id)
            && s.role == "host"
        {
            ui.separator();
            if action(
                ui,
                tr!(move_or_remove),
                Some(Glyph::Layout),
                Kind::Quiet,
                true,
                p,
            ) {
                self.navigate(Panel::Device(d.id.clone()), s)
            }
        }
    }
}
