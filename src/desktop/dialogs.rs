use super::*;

pub(super) fn label(ui: &mut Ui, t: &str, p: Palette) {
    ui.label(RichText::new(t).font(font(14., true)).color(p.ink));
}
pub(super) fn note(ui: &mut Ui, t: &str, p: Palette) {
    ui.label(RichText::new(t).font(font(14., false)).color(p.muted));
}
pub(super) fn action(
    ui: &mut Ui,
    t: &str,
    mark: Option<Glyph>,
    kind: Kind,
    enabled: bool,
    p: Palette,
) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::hover());
    button(ui, r, t, mark, kind, enabled, p).clicked() && enabled
}
fn field(ui: &mut Ui, content: &mut String, hint: &str, on: bool) -> bool {
    let response = ui.add_enabled(
        on,
        TextEdit::singleline(content)
            .desired_width(f32::INFINITY)
            .char_limit(64)
            .margin(Margin::symmetric(12, 10))
            .hint_text(hint)
            .font(font(16., false)),
    );
    response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
}
pub(super) fn row(ui: &mut Ui, t: &str, g: Glyph, selected: bool, p: Palette) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::hover());
    let desc = match g {
        Glyph::Copy => format!("复制 {t}"),
        _ => t.to_owned(),
    };
    let resp = target(
        ui,
        r,
        ("row", ui.next_auto_id()),
        &desc,
        true,
        Sense::click(),
    );
    let hot = resp.hovered() || selected;
    let c = ui.painter();
    c.rect_filled(r, 9, if hot { p.wash } else { p.bg });
    outline(
        c,
        r,
        9,
        if hot {
            tint(p.blue, p.surface, 0.36)
        } else {
            p.border
        },
    );
    text(
        c,
        r.left_center() + vec2(13., 0.),
        Align2::LEFT_CENTER,
        fit(c, t, font(14., selected), r.width() - 52.),
        14.,
        selected,
        if hot { p.blue } else { p.ink },
    );
    icon(
        c,
        g,
        r.right_center() - vec2(21., 0.),
        17.,
        if hot { p.blue } else { p.muted },
    );
    resp.clicked()
}
pub(super) fn toggle(ui: &mut Ui, t: &str, v: &mut bool, p: Palette) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
    let resp = target(ui, r, ("toggle", t), t, true, Sense::click());
    if resp.clicked() {
        *v = !*v
    }
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, *v, t));
    let c = ui.painter();
    let b = Rect::from_center_size(r.left_center() + vec2(11., 0.), vec2(19., 19.));
    c.rect_filled(b, 5, if *v { p.blue } else { p.bg });
    outline(
        c,
        b,
        5,
        if *v || resp.hovered() {
            p.blue
        } else {
            p.muted
        },
    );
    if *v {
        icon(c, Glyph::Check, b.center(), 15., p.surface)
    }
    text(
        c,
        r.left_center() + vec2(31., 0.),
        Align2::LEFT_CENTER,
        t,
        15.,
        false,
        if resp.hovered() { p.blue } else { p.ink },
    );
    resp.clicked()
}
fn copy(ui: &mut Ui, t: &str, p: Palette) -> bool {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.), Sense::hover());
    ui.painter().rect_filled(r, 10, p.wash);
    text(
        ui.painter(),
        r.left_center() + vec2(14., 0.),
        Align2::LEFT_CENTER,
        t,
        24.,
        true,
        p.blue,
    );
    icon(
        ui.painter(),
        Glyph::Copy,
        r.right_center() - vec2(23., 0.),
        18.,
        p.blue,
    );
    if target(
        ui,
        r,
        "copy-locator",
        &format!("复制连接码 {t}"),
        true,
        Sense::click(),
    )
    .on_hover_text("复制连接码")
    .clicked()
    {
        ui.ctx().copy_text(t.to_string());
        true
    } else {
        false
    }
}

impl Window {
    pub(super) fn dismiss(&mut self) {
        self.end_confirmation();
        self.error.clear();
        self.remember = false;
        self.panel = match self.panel {
            Panel::Grant(0, _) => Panel::Views,
            Panel::Grant(session, _) => Panel::Peer(session),
            Panel::Reply(..) => Panel::Main,
            Panel::Close => self.previous.clone(),
            Panel::Forget(ref id) => Panel::Device(id.clone()),
            Panel::ForgetHost(_) => Panel::Settings,
            Panel::Waiting | Panel::Pair(_) => {
                self.simple("cancelInvite");
                Panel::Main
            }
            _ => Panel::Main,
        };
    }
    pub(super) fn dialog(&mut self, ctx: &Context, s: &Snapshot, p: Palette) {
        let page = self.panel.clone();
        let title = match &page {
            Panel::Views => "设备画面",
            Panel::Grant(0, _) => "确认本机预览",
            Panel::Grant(..) => "发起互看邀请",
            Panel::Reply(..) => "画面邀请",
            Panel::Peer(_) => "共享画面",
            Panel::Settings => "设置",
            Panel::Guide => "键盘如何跟随鼠标",
            Panel::Close => "关闭 Omni Arrow",
            Panel::Add => "添加设备",
            Panel::Host => "启动共享",
            Panel::Join => "连接主机",
            Panel::Waiting => "等待设备连接",
            Panel::Pair(_) => "核对配对码",
            Panel::Device(_) => "设备详情",
            Panel::Target("mouse") => "鼠标控制",
            Panel::Target(_) => "键盘控制",
            Panel::Forget(_) => "移除设备",
            Panel::ForgetHost(_) => "移除主机信任",
            Panel::Main => return,
        };
        let w = if page == Panel::Settings { 444. } else { 398. };
        let frame = Frame::window(&ctx.style())
            .fill(p.surface)
            .inner_margin(25)
            .corner_radius(17)
            .stroke(Stroke::new(1.0_f32, p.border));
        let id = Id::new((
            "dialog",
            title,
            match page {
                Panel::Grant(session, mode) => (session, mode as u64),
                Panel::Reply(session, invite) => (session, invite.id),
                Panel::Peer(session) => (session, 0),
                _ => (0, 0),
            },
        ));
        let area =
            Modal::default_area(id).default_size(vec2(w + 52., ctx.content_rect().height() - 30.));
        let modal = Modal::new(id)
            .area(area)
            .frame(frame)
            .backdrop_color(Color32::from_rgba_premultiplied(6, 11, 23, 94))
            .show(ctx, |ui| {
                ui.set_width(w);
                // Area remembers the previous content height. Recompute the budget
                // from the window so reopening cannot progressively shrink a scroll area.
                ui.set_max_height((ctx.content_rect().height() - 100.).max(340.));
                let (r, _) = ui.allocate_exact_size(vec2(w, 32.), Sense::hover());
                text(
                    ui.painter(),
                    r.left_center(),
                    Align2::LEFT_CENTER,
                    title,
                    21.,
                    true,
                    p.ink,
                );
                let cross =
                    Rect::from_center_size(r.right_center() - vec2(12., 0.), Vec2::splat(31.));
                if button(ui, cross, "", Some(Glyph::Cross), Kind::Quiet, true, p)
                    .on_hover_text("取消")
                    .clicked()
                {
                    self.dismiss();
                    return;
                }
                ui.add_space(7.);
                if page == Panel::Close {
                    // The three actions must stay visible, even after a resize.
                    self.close_dialog(ui, s, p);
                    self.dialog_error(ui, p);
                    return;
                }
                let settings = page == Panel::Settings;
                let footer = if settings { 64. } else { 0. };
                let max = (ctx.content_rect().height() - 163. - footer).max(240.);
                ScrollArea::vertical()
                    .max_height(max)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_width(w);
                        self.dialog_body(ui, s, p, &page, w);
                        self.dialog_error(ui, p);
                    });
                if settings {
                    self.settings_footer(ui, p);
                }
            });
        if modal.should_close() && self.panel == page {
            self.dismiss();
        }
    }

    fn dialog_error(&self, ui: &mut Ui, p: Palette) {
        if !self.error.is_empty() {
            ui.add_space(6.);
            ui.label(RichText::new(&self.error).color(p.red).size(14.));
        }
    }

    fn dialog_body(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette, page: &Panel, w: f32) {
        match page {
            Panel::Views => self.views(ui, s, p),
            Panel::Grant(id, mode) => self.grant_view(ui, *id, *mode, None, p),
            Panel::Reply(id, invite) => self.grant_view(ui, *id, invite.mode, Some(*invite), p),
            Panel::Peer(id) => self.peer_view(ui, s, *id, p),
            Panel::Settings => self.settings(ui, s, p),
            Panel::Host | Panel::Add | Panel::Join => self.connect_dialog(ui, s, p),
            Panel::Waiting => {
                if let Some(code) = crate::connect_code::encode(&s.address) {
                    note(
                        ui,
                        &format!(
                            "在{}电脑上点「连接主机」，输入这组连接码。",
                            direction(&s.invite)
                        ),
                        p,
                    );
                    if copy(ui, &format!("{}  {}", &code[..3], &code[3..]), p) {
                        self.toast(ui.ctx(), "连接码已复制");
                    }
                    note(
                        ui,
                        "两端均需 0.5.0 或更高版本。首次连接请核对三组配对码。",
                        p,
                    );
                    ui.add_space(2.);
                }
                if row(
                    ui,
                    &format!("主机地址    {}", s.address),
                    Glyph::Copy,
                    false,
                    p,
                ) {
                    ui.ctx().copy_text(s.address.clone());
                    self.toast(ui.ctx(), "地址已复制");
                }
                let prefix = self
                    .notice
                    .as_ref()
                    .filter(|(_, end)| ui.input(|i| i.time) < *end)
                    .map(|(t, _)| format!("{t}  ·  "))
                    .unwrap_or_default();
                note(ui, &format!("{prefix}邀请还剩 {} 秒", s.remaining), p);
                ui.add_space(6.);
                if action(ui, "取消邀请", None, Kind::Line, true, p) {
                    self.dismiss();
                }
            }
            Panel::Pair(code) => {
                if let Some(pair) = &s.pair {
                    label(ui, &format!("{}   ·   {}", pair.peer.name, pair.peer.os), p);
                    note(
                        ui,
                        "核对另一台电脑的名称和下方三组配对码。两边的字母和数字完全一致后，在两端分别确认。",
                        p,
                    );
                    let (r, response) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 72.), Sense::hover());
                    // Mirror only the visible comparison text into the native
                    // accessibility tree. Do not put it in a log or clipboard.
                    response.widget_info(|| WidgetInfo::labeled(WidgetType::Label, true, code));
                    ui.painter().rect_filled(r, 10, p.wash);
                    text(
                        ui.painter(),
                        r.center(),
                        Align2::CENTER_CENTER,
                        code,
                        30.,
                        true,
                        p.blue,
                    );
                    ui.add_space(6.);
                    if action(
                        ui,
                        if pair.approved {
                            "等待对方确认"
                        } else {
                            "一致，确认配对"
                        },
                        Some(Glyph::Check),
                        Kind::Solid,
                        !pair.approved,
                        p,
                    ) {
                        self.command(Command {
                            action: "approve".into(),
                            code: code.clone(),
                            ..Default::default()
                        });
                    }
                    if action(ui, "取消配对", None, Kind::Quiet, true, p) {
                        if pair.approved {
                            self.simple("cancelInvite");
                        } else {
                            self.command(Command {
                                action: "reject".into(),
                                code: code.clone(),
                                ..Default::default()
                            });
                        }
                    }
                }
            }
            Panel::Target(which) => {
                let mouse = *which == "mouse";
                note(
                    ui,
                    if mouse {
                        "选择鼠标要移到的设备。"
                    } else {
                        "手动选择会固定键盘目标。按 F11 可以恢复跟随。"
                    },
                    p,
                );
                ui.add_space(5.);
                for d in std::iter::once(&s.local).chain(s.devices.iter().filter(|d| d.online)) {
                    let current = if mouse {
                        &s.focus.mouse
                    } else {
                        &s.focus.keyboard
                    };
                    let selected = &d.id == current;
                    let name = fit(ui.painter(), &d.name, font(14., true), w - 120.);
                    let title = if d.id == LOCAL {
                        format!("{name}（本机）")
                    } else {
                        format!("{name} · {}", direction(&d.side))
                    };
                    if action(
                        ui,
                        &title,
                        selected.then_some(Glyph::Check),
                        Kind::Line,
                        s.ready,
                        p,
                    ) && self.command(Command {
                        action: "target".into(),
                        id: d.id.clone(),
                        which: which.to_string(),
                        ..Default::default()
                    }) {
                        self.panel = Panel::Main;
                    }
                }
                if !mouse
                    && s.focus.split
                    && action(
                        ui,
                        "恢复键盘跟随",
                        Some(Glyph::Unlink),
                        Kind::Quiet,
                        true,
                        p,
                    )
                    && self.simple("split")
                {
                    self.panel = Panel::Main
                }
            }
            Panel::Device(id) => {
                if let Some(d) = device(s, id) {
                    label(ui, &d.name, p);
                    note(
                        ui,
                        &format!(
                            "{}   ·   {} × {}   ·   {}",
                            d.os,
                            d.w,
                            d.h,
                            if d.online { "在线" } else { "离线" }
                        ),
                        p,
                    );
                    ui.add_space(10.);
                    label(ui, "相对本机的位置", p);
                    self.side = d.side.clone();
                    self.direction_picker(ui, s, false, p);
                    if self.side != d.side
                        && self.command(Command {
                            action: "layout".into(),
                            side: self.side.clone(),
                            id: id.clone(),
                            ..Default::default()
                        })
                    {
                        self.panel = Panel::Main;
                    }
                    note(ui, "选择已有设备的位置，将交换两台设备。", p);
                    ui.add_space(10.);
                    if let Some(peer) = self
                        .app
                        .previews
                        .all()
                        .into_iter()
                        .find(|v| v.device.id == d.id)
                        && action(
                            ui,
                            "设置设备画面",
                            Some(Glyph::Monitor),
                            Kind::Line,
                            true,
                            p,
                        )
                    {
                        self.navigate(Panel::Peer(peer.session), s);
                    }
                    if action(ui, "移除设备", Some(Glyph::Trash), Kind::Danger, true, p) {
                        self.panel = Panel::Forget(id.clone());
                    }
                } else {
                    self.panel = Panel::Main;
                }
            }
            Panel::Forget(_) | Panel::ForgetHost(_) => {
                let (op, id, addr, device_name) = match page {
                    Panel::Forget(id) => (
                        "forget",
                        id.clone(),
                        String::new(),
                        device(s, id).map_or("这台设备", |d| d.name.as_str()),
                    ),
                    Panel::ForgetHost(addr) => {
                        ("forgetHost", String::new(), addr.clone(), addr.as_str())
                    }
                    _ => unreachable!(),
                };
                note(
                    ui,
                    &format!("将断开与「{device_name}」的连接并移除信任。下次连接需要重新配对。"),
                    p,
                );
                ui.add_space(10.);
                if action(ui, "确认移除", Some(Glyph::Trash), Kind::Danger, true, p)
                    && self.command(Command {
                        action: op.into(),
                        id,
                        addr,
                        ..Default::default()
                    })
                {
                    self.panel = if op == "forget" {
                        Panel::Main
                    } else {
                        Panel::Settings
                    };
                }
                if action(ui, "取消", None, Kind::Line, true, p) {
                    self.dismiss();
                }
            }
            Panel::Guide => {
                for (title, tip) in [
                    (
                        "智能跟随",
                        "空闲时键鼠一起跨屏。跨屏前 0.9 秒内还在打字或仍有键按住，键盘就留在原处。松开按键并单击目标屏幕后再切换。",
                    ),
                    (
                        "点击跟随",
                        "鼠标先跨屏，键盘只在单击目标屏幕时跟过去。滚轮和右键不改变键盘目标。",
                    ),
                    ("始终同步", "每次成功跨屏，键盘和鼠标都切到目标设备。"),
                    (
                        "独立控制",
                        "选择键盘目标或按 F11 固定键盘。按 F12 随时收回键鼠。",
                    ),
                ] {
                    label(ui, title, p);
                    note(ui, tip, p);
                    ui.add_space(5.);
                }
            }
            Panel::Main | Panel::Close => {}
        }
    }

    fn close_dialog(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        if self.app.previews.sharing() {
            note(ui, "后台仍允许发送画面。可在「设备画面」中停止发送。", p);
        }
        note(
            ui,
            if self.tray_available {
                if cfg!(windows) {
                    "后台运行会保留连接。点击系统托盘中的 Omni Arrow 图标可返回窗口。"
                } else {
                    "后台运行会保留当前连接。可从菜单栏的箭头图标重新打开窗口。"
                }
            } else {
                "最小化后仍会保留当前连接，可从任务栏返回窗口。"
            },
            p,
        );
        if s.role != "idle" {
            note(
                ui,
                if s.role == "receiver" {
                    "退出应用会断开主机，停止接收键鼠输入。"
                } else {
                    "退出应用会停止共享并断开所有设备。"
                },
                p,
            );
        }
        ui.add_space(10.);
        toggle(ui, "不再询问", &mut self.remember, p);
        note(ui, "之后可以在「设置 → 关闭窗口时」修改。", p);
        ui.add_space(12.);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::hover());
        let bg = if self.tray_available { 130. } else { 168. };
        let exit = rect(row.right() - bg - 122., row.top(), 110., 40.);
        if button(
            ui,
            rect(row.left(), row.top(), 72., 40.),
            "取消",
            None,
            Kind::Quiet,
            true,
            p,
        )
        .clicked()
        {
            self.dismiss();
        }
        if button(ui, exit, "退出应用", None, Kind::Line, true, p).clicked() {
            self.apply_close(CloseChoice::Quit, ui.ctx());
        }
        if button(
            ui,
            rect(row.right() - bg, row.top(), bg, 40.),
            self.background_name(),
            Some(Glyph::Minimize),
            Kind::Solid,
            true,
            p,
        )
        .clicked()
        {
            self.apply_close(CloseChoice::Background, ui.ctx());
        }
    }

    fn direction_picker(&mut self, ui: &mut Ui, s: &Snapshot, only_empty: bool, p: Palette) {
        let w = ui.available_width();
        let (row, _) = ui.allocate_exact_size(vec2(w, 39.), Sense::hover());
        for (idx, (side, g)) in SIDES
            .into_iter()
            .zip([Glyph::Left, Glyph::Right, Glyph::Up, Glyph::Bottom])
            .enumerate()
        {
            let ww = (w - 24.) / 4.;
            let b = rect(row.left() + idx as f32 * (ww + 8.), row.top(), ww, 39.);
            let on = !only_empty || !s.devices.iter().any(|d| d.side == side);
            if button(
                ui,
                b,
                direction(side),
                Some(g),
                if self.side == side {
                    Kind::Solid
                } else {
                    Kind::Line
                },
                on,
                p,
            )
            .clicked()
                && on
            {
                self.side = side.into();
            }
        }
    }
    fn connect_dialog(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let join = self.panel == Panel::Join;
        let add = self.panel == Panel::Add;
        if join {
            note(
                ui,
                "在键鼠所在的电脑上点「添加设备」，创建邀请后，在这里输入六位连接码。",
                p,
            );
            ui.add_space(5.);
            label(ui, "连接码或主机地址", p);
            let enter = field(
                ui,
                &mut self.join_address,
                "输入六位连接码，也可粘贴地址",
                true,
            );
            let input = self.join_address.trim();
            let valid = crate::connect_code::parse(input).is_some();
            if !valid
                && (enter
                    || !input.contains('.')
                        && input.chars().filter(|c| c.is_ascii_alphanumeric()).count() >= 6)
            {
                ui.colored_label(p.red, "请核对连接码，或输入完整的局域网地址。");
            }
            ui.add_space(6.);
            let mut go = (action(ui, "连接主机", Some(Glyph::Link), Kind::Solid, valid, p)
                || enter)
                && valid;
            if !s.hosts.is_empty() {
                ui.add_space(5.);
                label(ui, "重新连接已信任的主机", p);
                for a in &s.hosts {
                    if row(ui, a, Glyph::Right, false, p) {
                        self.join_address = a.clone();
                        go = true;
                    }
                }
            }
            if go
                && self.command(Command {
                    action: "join".into(),
                    addr: self.join_address.trim().into(),
                    ..Default::default()
                })
            {
                self.panel = Panel::Main;
            }
            return;
        }
        note(
            ui,
            if add {
                "选择位置并创建邀请，再到另一台电脑输入六位连接码。"
            } else {
                "已配对的设备可以直接连接。首次使用，请先添加设备。"
            },
            p,
        );
        ui.add_space(8.);
        let idle = s.role == "idle";
        if add {
            label(ui, "新设备放在本机的哪一侧", p);
            self.direction_picker(ui, s, true, p);
        }
        if idle {
            if !s.addresses.contains(&self.address) {
                self.address = s.addresses.first().cloned().unwrap_or_default();
            }
            if s.addresses.is_empty() {
                note(ui, "未找到局域网，请连接 Wi-Fi 或网线后刷新。", p);
            } else {
                let automatic = s.addresses.first() == Some(&self.address);
                let caption = if automatic {
                    "网络选项   ·   自动选择".into()
                } else {
                    format!("网络选项   ·   {}", self.address)
                };
                if row(
                    ui,
                    &caption,
                    if self.network_options {
                        Glyph::Up
                    } else {
                        Glyph::Down
                    },
                    false,
                    p,
                ) {
                    self.network_options = !self.network_options
                }
            }
            if self.network_options || s.addresses.is_empty() {
                if !s.addresses.is_empty() {
                    note(ui, "连不上时，改用两台电脑都连接的网络。", p);
                    ScrollArea::vertical()
                        .id_salt("networks")
                        .max_height(if ui.ctx().content_rect().height() < 635. {
                            86.
                        } else {
                            132.
                        })
                        .show(ui, |ui| {
                            for (i, a) in s.addresses.iter().enumerate() {
                                let chosen = *a == self.address;
                                let t = if i == 0 {
                                    format!("{a}    推荐")
                                } else {
                                    a.clone()
                                };
                                if row(
                                    ui,
                                    &t,
                                    if chosen { Glyph::Check } else { Glyph::Network },
                                    chosen,
                                    p,
                                ) {
                                    self.address = a.clone();
                                    self.network_options = false
                                }
                            }
                        });
                }
                if action(
                    ui,
                    "刷新网络地址",
                    Some(Glyph::Refresh),
                    Kind::Line,
                    true,
                    p,
                ) {
                    self.address.clear();
                    self.simple("refresh");
                }
            }
        }
        ui.add_space(12.);
        let enabled = (!idle || !s.addresses.is_empty()) && (!add || !self.side.is_empty());
        if action(
            ui,
            if add { "创建邀请" } else { "启动共享" },
            Some(if add { Glyph::Plus } else { Glyph::Play }),
            Kind::Solid,
            enabled,
            p,
        ) && self.command(Command {
            action: if add { "invite" } else { "host" }.into(),
            addr: if idle {
                self.address.clone()
            } else {
                s.address.clone()
            },
            side: self.side.clone(),
            ..Default::default()
        }) {
            self.panel = if add { Panel::Waiting } else { Panel::Main };
        }
        if !add
            && free_side(s).is_some()
            && action(ui, "添加新设备", Some(Glyph::Plus), Kind::Quiet, true, p)
        {
            self.navigate(Panel::Add, s);
        }
    }

    fn settings(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let idle = s.role == "idle";
        label(ui, "本机名称", p);
        let enter = field(ui, &mut self.name, "设备名称", idle);
        if !idle {
            note(ui, "停止共享后可更改设备名和主机信任。", p);
        }
        if idle
            && self.name != s.local.name
            && (action(ui, "保存名称", None, Kind::Solid, true, p) || enter)
            && self.command(Command {
                action: "rename".into(),
                name: self.name.trim().into(),
                ..Default::default()
            })
        {
            self.name = self.name.trim().into();
        }
        ui.add_space(3.);
        label(ui, "关闭窗口时", p);
        let mut choice = self.prefs.close;
        let bg = self.background_name();
        let name = |v| match v {
            CloseChoice::Ask => "每次询问",
            CloseChoice::Background => bg,
            CloseChoice::Quit => "退出应用",
        };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::hover());
        let w = (r.width() - 12.) / 3.;
        for (i, v) in [CloseChoice::Ask, CloseChoice::Background, CloseChoice::Quit]
            .into_iter()
            .enumerate()
        {
            let b = rect(r.left() + i as f32 * (w + 6.), r.top(), w, r.height());
            if button(
                ui,
                b,
                name(v),
                None,
                if v == choice { Kind::Solid } else { Kind::Line },
                true,
                p,
            )
            .clicked()
            {
                choice = v
            }
        }
        if choice != self.prefs.close {
            self.save(Preferences {
                close: choice,
                ..self.prefs
            });
        }
        let mut dark = self.prefs.dark;
        if toggle(ui, "深色外观", &mut dark, p) && self.save(Preferences { dark, ..self.prefs })
        {
            skin(ui.ctx(), dark);
        }
        ui.separator();
        label(ui, "本机局域网地址", p);
        if s.addresses.is_empty() {
            note(ui, "暂时没有可用地址", p);
        }
        for (i, addr) in s.addresses.iter().enumerate() {
            let confirmation = format!("已复制 {addr}");
            let copied = self
                .notice
                .as_ref()
                .is_some_and(|(text, end)| text == &confirmation && ui.input(|i| i.time) < *end);
            let t = if copied {
                confirmation.clone()
            } else if s.address == *addr && s.role == "host" {
                format!("{addr}    共享中")
            } else if i == 0 && idle {
                format!("{addr}    推荐")
            } else {
                addr.clone()
            };
            if row(
                ui,
                &t,
                if copied { Glyph::Check } else { Glyph::Copy },
                copied,
                p,
            ) {
                ui.ctx().copy_text(addr.clone());
                self.toast(ui.ctx(), confirmation);
            }
        }
        if !s.hosts.is_empty() {
            label(ui, "已信任的主机", p);
            for a in &s.hosts {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::hover());
                text(
                    ui.painter(),
                    r.left_center(),
                    Align2::LEFT_CENTER,
                    a,
                    14.,
                    false,
                    p.ink,
                );
                if button(
                    ui,
                    rect(r.right() - 115., r.top(), 115., r.height()),
                    "移除信任",
                    Some(Glyph::Unlink),
                    Kind::Danger,
                    idle,
                    p,
                )
                .clicked()
                    && idle
                {
                    self.panel = Panel::ForgetHost(a.clone());
                }
            }
        }
    }

    // Keep quit reachable even with a large system font or many interfaces.
    fn settings_footer(&mut self, ui: &mut Ui, p: Palette) {
        ui.separator();
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::hover());
        text(
            ui.painter(),
            row.left_center(),
            Align2::LEFT_CENTER,
            concat!("Omni Arrow   ·   ", env!("CARGO_PKG_VERSION")),
            13.,
            false,
            p.muted,
        );
        let exit = rect(row.right() - 178., row.top(), 178., 40.);
        if button(
            ui,
            exit,
            "退出 Omni Arrow",
            Some(Glyph::Power),
            Kind::Danger,
            true,
            p,
        )
        .clicked()
        {
            self.quit(ui.ctx());
        }
    }
}
