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
        let show = !hidden
            && matches!(
                self.panel,
                Panel::Main | Panel::Views | Panel::Peer(_) | Panel::Device(_) | Panel::Target(_)
            );
        let peers = self.app.previews.all();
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
        self.app.previews.confirming.store(false, Ordering::Release);
    }
    pub(super) fn begin_confirmation(&mut self, page: Panel) {
        debug_assert!(page.confirmation());
        self.app.previews.confirming.store(true, Ordering::Release);
        self.panel = page;
    }
    fn view_peer(&self, session: u64) -> Option<Arc<Peer>> {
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
            self.error = "这次邀请已失效，请重新选择设备。".into();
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
            format!("仅在本机显示{}", mode.label())
        } else if !mutual {
            format!("「{name}」想查看你的{}", mode.label())
        } else if reply.is_some() {
            format!("「{name}」想与你互看{}", mode.label())
        } else {
            format!("与「{name}」互看{}", mode.label())
        };
        label(ui, &title, p);
        if local {
            note(ui, "仅更改本机卡片，不会向其他设备发送画面。", p);
        } else {
            note(
                ui,
                &format!(
                    "{}   ·   设备标识 {}",
                    peer.device.os,
                    peer.device.id.chars().take(12).collect::<String>()
                ),
                p,
            );
            if reply.is_none() && matches!(peer.info().exchange, Exchange::Active(_)) {
                note(ui, "发出新邀请时会结束当前画面共享。", p);
            }
            note(
                ui,
                if mutual {
                    "双方同意后彼此可见，任一方都能随时结束。"
                } else {
                    "仅向这台电脑发送，它不会向你发送画面。"
                },
                p,
            );
        }
        ui.add_space(4.);
        if mode == Mode::Live {
            note(
                ui,
                if cfg!(target_os = "linux") {
                    "每秒最多一张缩略图，包含整个 X11 桌面的窗口和通知。"
                } else {
                    "每秒最多一张缩略图，包含主屏幕上的窗口和通知。"
                },
                p,
            );
            if cfg!(target_os = "macos") {
                note(ui, "首次使用可能需要允许 macOS 屏幕录制。", p);
            }
        } else {
            note(
                ui,
                "仅读取壁纸图片或从动态壁纸提取静态封面，可能包含私人照片。不会截屏。",
                p,
            );
        }
        if !local {
            note(ui, "仅本次连接有效。转到后台仍可发送。", p);
        }
        note(ui, "确认时远程键鼠已暂停，请使用本机键鼠。", p);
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
            (true, ..) => "开启本机预览",
            (_, None, _, Mode::Live) => "邀请互看屏幕",
            (_, None, ..) => "邀请互看壁纸",
            (_, _, true, Mode::Live) => "同意互看屏幕",
            (_, _, true, _) => "同意互看壁纸",
            (_, _, false, Mode::Live) => "允许查看我的屏幕",
            _ => "允许查看我的壁纸",
        };
        if action(ui, confirm, Some(Glyph::Check), Kind::Solid, ready, p) {
            if local {
                peer.select(mode);
                peer.allow(mode);
                self.dismiss();
            } else if let Some(invite) = reply {
                self.finish_request(peer.respond(invite, true));
            } else {
                self.finish_request(peer.request(mode, true));
            }
        } else if action(
            ui,
            if reply.is_some() { "拒绝" } else { "取消" },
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
        label(ui, "仅在本机预览", p);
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
                "互看时本机卡片显示发出的画面，结束后恢复这里的选择。"
            } else if selected == Mode::Static {
                "这里仅设置本机卡片，不会发送画面。"
            } else {
                me.info().status
            },
            p,
        );
        if selected != Mode::Static
            && let Some((_, image, _)) = self.pictures.get(&me.device.id)
        {
            ui.vertical_centered(|ui| {
                ui.add(Image::new((image.id(), vec2(144., 81.))).corner_radius(7));
            });
        }
        ui.add_space(6.);
        ui.separator();
        label(ui, "与其他电脑互看", p);
        if peers.len() == 1 {
            note(
                ui,
                if s.ready && (s.controller.is_some() || s.devices.iter().any(|d| d.online)) {
                    "请在两台电脑上打开支持互看的新版应用。"
                } else {
                    "连接后，点对方的屏幕即可发起邀请。"
                },
                p,
            );
        }
        for peer in &peers[1..] {
            let i = peer.info();
            let caption = match i.exchange {
                Exchange::Incoming(_) => "查看邀请",
                Exchange::Outgoing(_) => "等待答复",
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
        if action(ui, "完成", None, Kind::Line, true, p) {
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
            note(ui, "请在对方电脑上升级 Omni Arrow，键鼠共享仍可使用。", p);
        } else if let Exchange::Incoming(v) = i.exchange {
            note(
                ui,
                &format!(
                    "对方想{}{}",
                    if v.mutual {
                        "与你互看"
                    } else {
                        "查看你的"
                    },
                    v.mode.label()
                ),
                p,
            );
            if action(ui, "查看邀请", Some(Glyph::Monitor), Kind::Solid, true, p) {
                self.begin_confirmation(Panel::Reply(session, v));
            }
        } else if let Exchange::Outgoing(v) = i.exchange {
            note(
                ui,
                &format!("已邀请对方确认{}，两分钟内有效。", v.mode.label()),
                p,
            );
            if action(ui, "取消邀请", None, Kind::Line, true, p) {
                peer.end_view(v);
                self.dismiss();
            }
        } else {
            if let Exchange::Active(v) = i.exchange {
                let state = if v.mutual {
                    "正在互看"
                } else if i.grant != Mode::Static {
                    "正在分享"
                } else {
                    "正在查看"
                };
                label(ui, &format!("{state}{}", v.mode.label()), p);
                if i.selected != Mode::Static {
                    note(ui, &format!("对方画面  ·  {}", i.status), p);
                }
                if i.grant != Mode::Static {
                    note(ui, &format!("我的画面  ·  {}", i.sending), p);
                }
                if action(ui, "结束画面共享", Some(Glyph::Stop), Kind::Danger, true, p) {
                    peer.end_view(v);
                    self.dismiss();
                    return;
                }
                ui.separator();
            } else if let Some(message) = peer.take_message() {
                note(ui, message, p);
            }
            let (switch, _) =
                ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::hover());
            ui.painter().rect_filled(switch, 11, p.bg);
            outline(ui.painter(), switch, 11, p.border);
            let width = (switch.width() - 8.) * 0.5;
            for (only, caption, glyph) in [
                (false, "双方互看", Glyph::Sync),
                (true, "只看对方", Glyph::Monitor),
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
                    "对方同意后，你能看到对方的画面，本机不会发送画面。"
                } else {
                    "双方同意后，你和对方都能看到彼此的画面。"
                },
                p,
            );
            for mode in [Mode::Wallpaper, Mode::Live] {
                let current = matches!(i.exchange, Exchange::Active(v)
                    if v.mode == mode && v.mutual != self.receive_only && i.selected == mode);
                let title = match (self.receive_only, mode) {
                    (false, Mode::Live) => "互看实时屏幕",
                    (false, _) => "互看桌面壁纸",
                    (true, Mode::Live) => "请求查看实时屏幕",
                    _ => "请求查看桌面壁纸",
                };
                let subtitle = if mode == Mode::Wallpaper {
                    "静态封面，不含窗口"
                } else {
                    "包含窗口和通知，每秒最多更新一次"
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
                        self.finish_request(peer.request(mode, false))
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
                "调整位置或移除设备",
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
