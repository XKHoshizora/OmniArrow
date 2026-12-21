use super::*;
use crate::activity::LinkEffect;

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
        Glyph::Copy => tr!(copy_value, t),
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
    let width = ui.available_width();
    let title = ui.painter().layout(
        t.into(),
        font(15., false),
        Color32::PLACEHOLDER,
        (width - 31.).max(1.),
    );
    let (r, _) =
        ui.allocate_exact_size(vec2(width, (title.size().y + 10.).max(34.)), Sense::hover());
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
    c.galley(
        r.left_center() + vec2(31., -0.5 * title.size().y),
        title,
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
        &tr!(copy_code_value, t),
        true,
        Sense::click(),
    )
    .on_hover_text(tr!(copy_code))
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
        if self.panel == Panel::Welcome
            || self.guided
                && matches!(
                    self.panel,
                    Panel::Add | Panel::Join | Panel::Host | Panel::Waiting | Panel::Pair(_)
                )
        {
            self.finish_guide();
        }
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
            Panel::Welcome => tr!(guide),
            Panel::Views => tr!(previews),
            Panel::Grant(0, _) => tr!(confirm_local),
            Panel::Grant(..) => tr!(invite_views),
            Panel::Reply(..) => tr!(view_invite),
            #[cfg(target_os = "macos")]
            Panel::Permission(_, Mode::Wallpaper) => tr!(cover_title),
            #[cfg(target_os = "macos")]
            Panel::Permission(..) => tr!(permit_help),
            Panel::Peer(_) => tr!(share_views),
            Panel::Settings => tr!(settings),
            Panel::Guide => tr!(follow_guide),
            Panel::Close => tr!(close_app),
            Panel::Add => tr!(add),
            Panel::Host => tr!(start),
            Panel::Join => tr!(join),
            Panel::Waiting => tr!(waiting),
            Panel::Pair(_) if s.pair.as_ref().is_some_and(|a| a.upgrading) => tr!(upgrade_pair),
            Panel::Pair(_) => tr!(compare),
            Panel::Device(_) => tr!(device_details),
            Panel::Target("mouse") => tr!(mouse_target),
            Panel::Target(_) => tr!(keyboard_target),
            Panel::Forget(_) => tr!(remove_device),
            Panel::ForgetHost(_) => tr!(forget_host),
            Panel::Main => return,
        };
        let w = match page {
            Panel::Settings => 468.,
            Panel::Welcome => 480.,
            Panel::Grant(..) | Panel::Reply(..) | Panel::Peer(_) | Panel::Views | Panel::Close => {
                440.
            }
            _ => 418.,
        };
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
                if page == Panel::Settings {
                    let help = tr!(replay);
                    let help_w = measure(ui.painter(), help, 14., true) + 46.;
                    let at = rect(r.right() - help_w - 42., r.top(), help_w, 32.);
                    if button(ui, at, help, Some(Glyph::Info), Kind::Quiet, true, p).clicked() {
                        self.navigate(Panel::Welcome, s);
                        return;
                    }
                }
                let cross =
                    Rect::from_center_size(r.right_center() - vec2(12., 0.), Vec2::splat(31.));
                if button(ui, cross, "", Some(Glyph::Cross), Kind::Quiet, true, p)
                    .on_hover_text(tr!(cancel))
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
                if page == Panel::Settings {
                    self.settings(ui, s, p);
                    return;
                }
                let max = (ctx.content_rect().height() - 163.).max(240.);
                ScrollArea::vertical()
                    .max_height(max)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_width(w);
                        self.dialog_body(ui, s, p, &page, w);
                        self.dialog_error(ui, p);
                    });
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
            Panel::Welcome => self.welcome(ui, s, p),
            Panel::Views => self.views(ui, s, p),
            Panel::Grant(id, mode) => self.grant_view(ui, *id, *mode, None, p),
            Panel::Reply(id, invite) => self.grant_view(ui, *id, invite.mode, Some(*invite), p),
            #[cfg(target_os = "macos")]
            Panel::Permission(session, mode) => self.view_permission(ui, *session, *mode, p),
            Panel::Peer(id) => self.peer_view(ui, s, *id, p),
            Panel::Settings => unreachable!("fixed settings frame"),
            Panel::Host | Panel::Add | Panel::Join => self.connect_dialog(ui, s, p),
            Panel::Waiting => {
                if self.guided {
                    self.guide_progress(ui, 1, p);
                }
                if let Some(code) = crate::connect_code::encode(&s.address) {
                    note(ui, &tr!(waiting_hint, direction(&s.invite)), p);
                    if copy(ui, &format!("{}  {}", &code[..3], &code[3..]), p) {
                        self.toast(ui.ctx(), tr!(code_copied));
                    }
                    note(ui, tr!(compatibility), p);
                    ui.add_space(2.);
                }
                if row(ui, &tr!(host_address, s.address), Glyph::Copy, false, p) {
                    ui.ctx().copy_text(s.address.clone());
                    self.toast(ui.ctx(), tr!(address_copied));
                }
                let prefix = self
                    .notice
                    .as_ref()
                    .filter(|(_, end)| ui.input(|i| i.time) < *end)
                    .map(|(t, _)| format!("{t}  ·  "))
                    .unwrap_or_default();
                note(ui, &tr!(invite_time, prefix, s.remaining), p);
                #[cfg(windows)]
                note(ui, tr!(windows_firewall), p);
                ui.add_space(6.);
                if action(ui, tr!(cancel_invite), None, Kind::Line, true, p) {
                    self.dismiss();
                }
            }
            Panel::Pair(code) => {
                if self.guided {
                    self.guide_progress(ui, 2, p);
                }
                if let Some(pair) = &s.pair {
                    label(ui, &format!("{}   ·   {}", pair.peer.name, pair.peer.os), p);
                    note(
                        ui,
                        if pair.upgrading {
                            tr!(upgrade_hint)
                        } else {
                            tr!(compare_hint)
                        },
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
                            tr!(waiting_confirmation)
                        } else {
                            tr!(approve)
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
                    if action(ui, tr!(cancel_pair), None, Kind::Quiet, true, p) {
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
                        tr!(mouse_choice)
                    } else {
                        tr!(keyboard_choice)
                    },
                    p,
                );
                ui.add_space(5.);
                for d in std::iter::once(&s.local).chain(
                    s.devices
                        .iter()
                        .filter(|d| d.online && !s.paused.contains(&d.id)),
                ) {
                    let current = if mouse {
                        &s.focus.mouse
                    } else {
                        &s.focus.keyboard
                    };
                    let selected = &d.id == current;
                    let name = fit(ui.painter(), &d.name, font(14., true), w - 120.);
                    let title = if d.id == LOCAL {
                        tr!(this_device, name)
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
                        tr!(resume_follow),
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
                            if d.online { tr!(online) } else { tr!(offline) }
                        ),
                        p,
                    );
                    ui.add_space(10.);
                    label(ui, tr!(position), p);
                    self.side = d.side.clone();
                    if self.direction_picker(ui, s, false, p)
                        && self.command(Command {
                            action: "layout".into(),
                            side: self.side.clone(),
                            id: id.clone(),
                            ..Default::default()
                        })
                    {
                        self.panel = Panel::Main;
                    }
                    note(ui, tr!(swap_tip), p);
                    ui.add_space(10.);
                    if let Some(peer) = self
                        .app
                        .previews
                        .all()
                        .into_iter()
                        .find(|v| v.device.id == d.id)
                        && action(
                            ui,
                            tr!(configure_view),
                            Some(Glyph::Monitor),
                            Kind::Line,
                            true,
                            p,
                        )
                    {
                        self.navigate(Panel::Peer(peer.session), s);
                    }
                    if action(
                        ui,
                        tr!(remove_device),
                        Some(Glyph::Trash),
                        Kind::Danger,
                        true,
                        p,
                    ) {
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
                        device(s, id).map_or(tr!(device), |d| d.name.as_str()),
                    ),
                    Panel::ForgetHost(addr) => {
                        ("forgetHost", String::new(), addr.clone(), addr.as_str())
                    }
                    _ => unreachable!(),
                };
                note(ui, &tr!(remove_warning, device_name), p);
                ui.add_space(10.);
                if action(
                    ui,
                    tr!(confirm_remove),
                    Some(Glyph::Trash),
                    Kind::Danger,
                    true,
                    p,
                ) && self.command(Command {
                    action: op.into(),
                    id,
                    addr,
                    ..Default::default()
                }) {
                    self.panel = if op == "forget" {
                        Panel::Main
                    } else {
                        Panel::Settings
                    };
                }
                if action(ui, tr!(cancel), None, Kind::Line, true, p) {
                    self.dismiss();
                }
            }
            Panel::Guide => {
                for (title, tip) in [
                    (tr!(smart), tr!(smart_explain)),
                    (tr!(click), tr!(click_explain)),
                    (tr!(always), tr!(always_explain)),
                    (tr!(independent), tr!(independent_tip)),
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
            note(ui, tr!(background_preview), p);
        }
        note(
            ui,
            if self.tray_available {
                if cfg!(windows) {
                    tr!(background_win)
                } else {
                    tr!(background_mac)
                }
            } else {
                tr!(background_linux)
            },
            p,
        );
        if s.role != "idle" {
            note(
                ui,
                if s.role == "receiver" {
                    tr!(quit_receiver)
                } else {
                    tr!(quit_host)
                },
                p,
            );
        }
        ui.add_space(10.);
        toggle(ui, tr!(remember_close), &mut self.remember, p);
        note(ui, tr!(remember_hint), p);
        ui.add_space(12.);
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::hover());
        // Size the three actions from the current font, including the
        // minimize icon. Japanese Cancel is wider than the old 72 pt slot.
        let width = |label: &str| measure(ui.painter(), label, 14., true).ceil() + 24.;
        let cancel = width(tr!(cancel)).max(72.);
        let quit = width(tr!(quit)).max(96.);
        let bg = (width(self.background_name()) + 24.)
            .max(130.)
            .min(row.width() - cancel - quit - 24.);
        let exit = rect(row.right() - bg - 12. - quit, row.top(), quit, 40.);
        if button(
            ui,
            rect(row.left(), row.top(), cancel, 40.),
            tr!(cancel),
            None,
            Kind::Quiet,
            true,
            p,
        )
        .clicked()
        {
            self.dismiss();
        }
        if button(ui, exit, tr!(quit), None, Kind::Line, true, p).clicked() {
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

    fn direction_picker(&mut self, ui: &mut Ui, s: &Snapshot, adding: bool, p: Palette) -> bool {
        let compact = ui.ctx().content_rect().height() < 635.;
        let h = if compact { 32. } else { 38. };
        let gap = if compact { 5. } else { 8. };
        let w = ui.available_width();
        let (area, _) = ui.allocate_exact_size(vec2(w, 3. * h + 2. * gap), Sense::hover());
        let mid = area.center();
        let width = ((w - 2. * gap) / 3.).min(128.);
        let span = width + gap;
        let mut clicked = false;
        let label = tr!(local);
        let start = mid - vec2((measure(ui.painter(), label, 13., true) + 25.) / 2., 0.);
        icon(
            ui.painter(),
            Glyph::Monitor,
            start + vec2(9., 0.),
            18.,
            p.muted,
        );
        text(
            ui.painter(),
            start + vec2(25., 0.),
            Align2::LEFT_CENTER,
            label,
            13.,
            true,
            p.muted,
        );
        for (side, (g, delta)) in SIDES.into_iter().zip([
            (Glyph::Left, vec2(-span, 0.)),
            (Glyph::Right, vec2(span, 0.)),
            (Glyph::Up, vec2(0., -h - gap)),
            (Glyph::Bottom, vec2(0., h + gap)),
        ]) {
            let b = Rect::from_center_size(mid + delta, vec2(width, h));
            let selected = self.side == side;
            let response = button(
                ui,
                b,
                direction(side),
                Some(g),
                if selected { Kind::Solid } else { Kind::Line },
                true,
                p,
            );
            if response.clicked() {
                self.side = side.into();
                clicked = true;
            }
            if response.has_focus() {
                for (key, dir) in [
                    (Key::ArrowLeft, "left"),
                    (Key::ArrowRight, "right"),
                    (Key::ArrowUp, "up"),
                    (Key::ArrowDown, "down"),
                ] {
                    if ui.input(|i| i.key_pressed(key)) {
                        self.side = dir.into();
                        clicked = true;
                    }
                }
            }
        }
        if adding
            && SIDES.contains(&self.side.as_str())
            && crate::layout::vacant(&s.positions, &self.side)
                != s.positions[LOCAL].step(&self.side)
        {
            note(ui, tr!(extend_row), p);
        }
        clicked
    }
    fn connect_dialog(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        if self.guided && self.guide_back(ui, p) {
            self.finish_guide();
            self.navigate(Panel::Welcome, s);
            return;
        }
        let join = self.panel == Panel::Join;
        let add = self.panel == Panel::Add;
        #[cfg(target_os = "macos")]
        if s.role == "idle" && self.input_permission(ui, join, p) {
            return;
        }
        #[cfg(target_os = "macos")]
        if s.role == "idle" {
            self.network_permission(ui, s, p);
        }
        if join {
            note(ui, tr!(join_help), p);
            ui.add_space(5.);
            label(ui, tr!(code_or_address), p);
            let enter = field(ui, &mut self.join_address, tr!(code_hint), true);
            let input = self.join_address.trim();
            let valid = crate::connect_code::parse(input).is_some();
            if !valid
                && (enter
                    || !input.contains('.')
                        && input.chars().filter(|c| c.is_ascii_alphanumeric()).count() >= 6)
            {
                ui.colored_label(p.red, tr!(check_code));
            }
            ui.add_space(6.);
            let mut go =
                (action(ui, tr!(join), Some(Glyph::Link), Kind::Solid, valid, p) || enter) && valid;
            if !s.hosts.is_empty() {
                ui.add_space(5.);
                label(ui, tr!(saved_hosts), p);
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
                self.guiding_connection = self.guided;
                self.panel = Panel::Main;
            }
            return;
        }
        let compact = ui.ctx().content_rect().height() < 635.;
        if compact {
            ui.spacing_mut().item_spacing.y = 5.;
        }
        if !add || !self.network_options {
            note(
                ui,
                if add {
                    tr!(place_hint)
                } else {
                    tr!(paired_hint)
                },
                p,
            );
            ui.add_space(if compact { 1. } else { 8. });
        }
        let idle = s.role == "idle";
        if add {
            label(ui, tr!(where_screen), p);
            self.direction_picker(ui, s, true, p);
        }
        if idle {
            if !s.addresses.contains(&self.address) {
                self.address = s.addresses.first().cloned().unwrap_or_default();
            }
            if s.addresses.is_empty() {
                note(ui, tr!(no_network), p);
            } else {
                let automatic = s.addresses.first() == Some(&self.address);
                let caption = if automatic {
                    tr!(auto_network).into()
                } else {
                    tr!(network_selected, self.address)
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
                if action(ui, tr!(refresh), Some(Glyph::Refresh), Kind::Line, true, p) {
                    self.address.clear();
                    self.simple("refresh");
                }
                if !s.addresses.is_empty() {
                    if !compact {
                        note(ui, tr!(network_hint), p);
                    }
                    ScrollArea::vertical()
                        .id_salt("networks")
                        .max_height(if ui.ctx().content_rect().height() < 635. {
                            74.
                        } else {
                            132.
                        })
                        .show(ui, |ui| {
                            for (i, a) in s.addresses.iter().enumerate() {
                                let chosen = *a == self.address;
                                let t = if i == 0 {
                                    tr!(recommended_address, a)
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
            }
        }
        ui.add_space(12.);
        let enabled = (!idle || !s.addresses.is_empty()) && (!add || !self.side.is_empty());
        if action(
            ui,
            if add { tr!(create_invite) } else { tr!(start) },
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
            self.guiding_connection = self.guided && add;
            self.panel = if add { Panel::Waiting } else { Panel::Main };
        }
        if !add && action(ui, tr!(new_device), Some(Glyph::Plus), Kind::Quiet, true, p) {
            self.navigate(Panel::Add, s);
        }
    }

    fn settings(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let compact = ui.ctx().content_rect().height() < 635.;
        ui.spacing_mut().item_spacing.y = if compact { 6. } else { 8. };
        let pages = [
            SettingsPage::General,
            SettingsPage::Network,
            SettingsPage::Updates,
        ];
        let active = pages
            .iter()
            .position(|v| *v == self.settings_page)
            .unwrap_or(0);
        if let Some(tab) = welcome::segments(
            ui,
            "settings-pages",
            &[tr!(configure), tr!(address_more), tr!(updates)],
            active,
            p,
            |_, active| font(13., active),
        ) {
            self.settings_page = pages[tab];
            self.error.clear();
        }
        // The outer modal never scrolls. Each page keeps its own independent
        // offset and the header, refresh action and footer stay under the pointer.
        let height = (ui.ctx().content_rect().height() - 272.).clamp(245., 356.);
        let top = ui.cursor().top();
        if self.settings_page == SettingsPage::Network {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::hover());
            text(
                ui.painter(),
                r.left_center(),
                Align2::LEFT_CENTER,
                tr!(addresses),
                14.,
                true,
                p.ink,
            );
            let refresh = tr!(refresh);
            let width =
                (measure(ui.painter(), refresh, 14., true) + 51.).clamp(100., r.width() * 0.52);
            if button(
                ui,
                rect(r.right() - width, r.top() + 2., width, 34.),
                refresh,
                Some(Glyph::Refresh),
                Kind::Line,
                true,
                p,
            )
            .clicked()
            {
                self.simple("refresh");
            }
        } else {
            ui.add_space(5.);
        }
        let available = height - (ui.cursor().top() - top);
        let scroll = &mut ui.spacing_mut().scroll;
        scroll.floating = true;
        scroll.floating_width = 4.;
        scroll.bar_width = 7.;
        scroll.dormant_handle_opacity = 0.50;
        scroll.active_handle_opacity = 0.68;
        scroll.foreground_color = true;
        ScrollArea::vertical()
            .id_salt(("settings-body", self.settings_page))
            .max_height(available)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width((ui.available_width() - 12.).max(200.));
                match self.settings_page {
                    SettingsPage::General => self.preferences(ui, s, p),
                    SettingsPage::Network => self.network_settings(ui, s, p),
                    SettingsPage::Updates => self.update_settings(ui, s, p),
                }
                self.dialog_error(ui, p);
            });
        self.settings_footer(ui, p);
    }

    fn preferences(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let idle = s.role == "idle";
        label(ui, tr!(language), p);
        self.language_picker(ui, s, p);
        label(ui, tr!(link_motion), p);
        let effects = [LinkEffect::Breathe, LinkEffect::Static, LinkEffect::Traffic];
        let selected = effects
            .iter()
            .position(|&v| v == s.link_effect)
            .unwrap_or(0);
        if let Some(next) = welcome::segments(
            ui,
            "link-motion",
            &[tr!(link_breathe), tr!(link_static), tr!(link_traffic)],
            selected,
            p,
            |_, active| font(13., active),
        ) {
            self.command(Command {
                action: "linkEffect".into(),
                link_effect: Some(effects[next]),
                ..Default::default()
            });
        }
        note(
            ui,
            match s.link_effect {
                LinkEffect::Breathe => tr!(link_breathe_hint),
                LinkEffect::Static => tr!(link_static_hint),
                LinkEffect::Traffic => tr!(link_traffic_hint),
            },
            p,
        );
        ui.separator();
        label(ui, tr!(on_close), p);
        let mut choice = self.prefs.close;
        let bg = if self.tray_available && crate::i18n::current() != crate::i18n::Language::Zh {
            tr!(background_short)
        } else {
            self.background_name()
        };
        let name = |v| match v {
            CloseChoice::Ask => tr!(always_ask),
            CloseChoice::Background => bg,
            CloseChoice::Quit => tr!(quit),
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
        if toggle(ui, tr!(dark), &mut dark, p) && self.save(Preferences { dark, ..self.prefs }) {
            skin(ui.ctx(), dark);
        }
        #[cfg(windows)]
        if let Some(mut enabled) = self.launch_at_login
            && toggle(ui, tr!(setup_login), &mut enabled, p)
        {
            if !setup::set_login(enabled) {
                self.error = tr!(save_device_error).into();
            }
            self.launch_at_login = setup::login_enabled();
        }
        ui.separator();
        label(ui, tr!(computer_name), p);
        let enter = field(ui, &mut self.name, tr!(device_name), idle);
        if !idle {
            note(ui, tr!(stop_to_edit), p);
        }
        if idle
            && self.name != s.local.name
            && (action(ui, tr!(save_name), None, Kind::Solid, true, p) || enter)
            && self.command(Command {
                action: "rename".into(),
                name: self.name.trim().into(),
                ..Default::default()
            })
        {
            self.name = self.name.trim().into();
        }
        ui.add_space(3.);
        ui.separator();
        label(ui, tr!(saved_connections), p);
        let prefs = self.app.continuity();
        let (mut retry, mut launch) = (!prefs.no_retry, prefs.on_launch);
        let changed = toggle(ui, tr!(retry_connection), &mut retry, p);
        if (toggle(ui, tr!(resume_connection), &mut launch, p) || changed)
            && let Err(e) = self.app.set_continuity(retry, launch)
        {
            self.error = e.to_string();
        }
        note(ui, tr!(resume_tip), p);
        for (id, saved) in &prefs.views {
            if saved.resume_pin.is_none() {
                continue;
            }
            let name = fit(
                ui.painter(),
                &saved.name,
                font(14., true),
                ui.available_width() - 154.,
            );
            label(ui, &format!("{name} · {}", saved.mode.label()), p);
            if action(
                ui,
                tr!(revoke_resume),
                Some(Glyph::Stop),
                Kind::Danger,
                true,
                p,
            ) && let Err(e) = self.app.revoke_view(id)
            {
                self.error = e.to_string();
            }
        }
    }

    fn network_settings(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let idle = s.role == "idle";
        if s.addresses.is_empty() {
            note(ui, tr!(unavailable), p);
        }
        for (i, addr) in s.addresses.iter().enumerate() {
            let confirmation = tr!(copied_address, addr);
            let copied = self
                .notice
                .as_ref()
                .is_some_and(|(text, end)| text == &confirmation && ui.input(|i| i.time) < *end);
            let t = if copied {
                confirmation.clone()
            } else if s.address == *addr && s.role == "host" {
                tr!(active_address, addr)
            } else if i == 0 && idle {
                tr!(preferred_address, addr)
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
            ui.separator();
            label(ui, tr!(trusted_hosts), p);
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
                    tr!(forget),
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
        ui.separator();
        label(ui, tr!(security), p);
        note(ui, tr!(security_details), p);
        note(ui, tr!(network_trust_tip), p);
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
            tr!(quit_app),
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
