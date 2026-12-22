//! Shared desktop settings. Keep the tabs, list actions and quit outside the scroll area.
use super::{
    dialogs::{action, field, label, note, row},
    *,
};
use crate::activity::LinkEffect;

// Switches commit immediately. Checkboxes stay in confirmation dialogs only.
pub(super) fn switch(ui: &mut Ui, title: &str, glyph: Glyph, on: &mut bool, p: Palette) -> bool {
    let w = ui.available_width();
    let label = ui
        .painter()
        .layout(title.into(), font(14., false), p.ink, (w - 78.).max(1.));
    let (r, _) = ui.allocate_exact_size(vec2(w, (label.size().y + 10.).max(34.)), Sense::hover());
    let res = button_response(ui, r, ("switch", title), title, true, Sense::click());
    if res.clicked() {
        *on = !*on;
    }
    res.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, *on, title));
    let c = ui.painter();
    let tinting = if ui.style().animation_time > 0. {
        ui.ctx().animate_bool_responsive(res.id, *on)
    } else if *on {
        1.
    } else {
        0.
    };
    let track = Rect::from_center_size(r.right_center() - vec2(20., 0.), vec2(36., 21.));
    let idle = if res.hovered() {
        p.muted
    } else {
        tint(p.surface, p.muted, 0.66)
    };
    c.rect_filled(track, 11, tint(idle, p.blue, tinting));
    c.circle_filled(
        track.left_center() + vec2(10.5 + 15. * tinting, 0.),
        7.5,
        p.surface,
    );
    if res.has_focus() {
        outline(c, track.expand(3.), 14, p.blue);
    }
    icon(
        c,
        glyph,
        r.left_center() + vec2(10., 0.),
        17.,
        if res.hovered() { p.blue } else { p.muted },
    );
    c.galley(
        r.left_center() + vec2(27., -label.size().y / 2.),
        label,
        p.ink,
    );
    res.clicked()
}

fn heading(ui: &mut Ui, title: &str, glyph: Glyph, help: Option<&str>, p: Palette) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::hover());
    icon(
        ui.painter(),
        glyph,
        r.left_center() + vec2(10., 0.),
        17.,
        p.muted,
    );
    let name = text(
        ui.painter(),
        r.left_center() + vec2(27., 0.),
        Align2::LEFT_CENTER,
        title,
        14.,
        true,
        p.ink,
    );
    if let Some(tip) = help {
        let at = Rect::from_center_size(name.right_center() + vec2(18., 0.), Vec2::splat(24.));
        icon_action(ui, at, Glyph::Info, tip, p);
    }
}

impl Window {
    pub(super) fn settings(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let compact = ui.ctx().content_rect().height() < 635.;
        ui.spacing_mut().item_spacing.y = if compact { 5. } else { 8. };
        let pages = [
            SettingsPage::General,
            SettingsPage::Devices,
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
            &[
                tr!(configure),
                tr!(device_prefs),
                tr!(network_tab),
                tr!(updates),
            ],
            active,
            p,
            |_, active| font(13., active),
        ) {
            self.settings_page = pages[tab];
            self.error.clear();
        }
        // The outer modal never scrolls. Each page keeps its own independent
        // offset and the header, refresh action and footer stay under the pointer.
        let height = (ui.ctx().content_rect().height() - 246.).clamp(245., 372.);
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
            let at = Rect::from_center_size(r.right_center() - vec2(17., 0.), Vec2::splat(34.));
            if icon_action(ui, at, Glyph::Refresh, tr!(refresh), p).clicked() {
                self.simple("refresh");
            }
        } else {
            ui.add_space(5.);
        }
        let available = height - (ui.cursor().top() - top);
        let scroll = &mut ui.spacing_mut().scroll;
        scroll.floating = true;
        scroll.floating_width = 3.;
        scroll.bar_width = 5.;
        scroll.dormant_handle_opacity = 0.35;
        scroll.active_handle_opacity = 0.68;
        scroll.foreground_color = false;
        ScrollArea::vertical()
            .id_salt(("settings-body", self.settings_page))
            .max_height(available)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width((ui.available_width() - 12.).max(200.));
                match self.settings_page {
                    SettingsPage::General => self.preferences(ui, s, p),
                    SettingsPage::Devices => self.device_settings(ui, s, p),
                    SettingsPage::Network => self.network_settings(ui, s, p),
                    SettingsPage::Updates => self.update_settings(ui, s, p),
                }
                self.dialog_error(ui, p);
            });
        self.settings_footer(ui, p);
    }

    fn preferences(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        heading(ui, tr!(language), Glyph::Language, None, p);
        self.language_picker(ui, s, p);
        #[cfg(windows)]
        self.input_compatibility(ui, s, p);
        let hint = match s.link_effect {
            LinkEffect::Breathe => tr!(link_breathe_hint),
            LinkEffect::Static => tr!(link_static_hint),
            LinkEffect::Traffic => tr!(link_traffic_hint),
        };
        heading(ui, tr!(link_motion), Glyph::Activity, Some(hint), p);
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
        heading(ui, tr!(on_close), Glyph::Window, None, p);
        let bg = if self.tray_available && crate::i18n::current() != crate::i18n::Language::Zh {
            tr!(background_short)
        } else {
            self.background_name()
        };
        let choices = [CloseChoice::Ask, CloseChoice::Background, CloseChoice::Quit];
        if let Some(i) = welcome::segments(
            ui,
            "close-action",
            &[tr!(always_ask), bg, tr!(quit)],
            choices
                .iter()
                .position(|v| *v == self.prefs.close)
                .unwrap_or_default(),
            p,
            |_, active| font(13., active),
        ) {
            self.save(Preferences {
                close: choices[i],
                ..self.prefs
            });
        }
        ui.separator();
        let mut dark = self.prefs.dark;
        if switch(ui, tr!(dark), Glyph::Moon, &mut dark, p)
            && self.save(Preferences { dark, ..self.prefs })
        {
            skin(ui.ctx(), dark);
        }
        #[cfg(windows)]
        if let Some(mut enabled) = self.launch_at_login
            && switch(ui, tr!(setup_login), Glyph::Startup, &mut enabled, p)
        {
            if !setup::set_login(enabled) {
                self.error = tr!(save_device_error).into();
            }
            self.launch_at_login = setup::login_enabled();
        }
    }

    #[cfg(windows)]
    fn input_compatibility(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        use crate::router::relay::Mode;
        let mode = self.app.compatibility();
        let available = s.role == "host"
            && s.ready
            && s.devices
                .iter()
                .any(|d| d.online && !s.paused.contains(&d.id));
        let active = mode == Mode::Active;
        let pending = matches!(mode, Mode::Starting | Mode::Stopping);
        let hint = match mode {
            Mode::ElevatedApp => tr!(compat_elevated),
            Mode::Active => tr!(compat_on),
            Mode::Starting => tr!(compat_starting),
            Mode::Stopping => tr!(compat_stopping),
            Mode::Cancelled => tr!(compat_cancelled),
            Mode::Failed => tr!(compat_failed),
            _ if !available => tr!(compat_host),
            _ => tr!(compat_hint),
        };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::hover());
        let at = r.left_center() + vec2(10., 0.);
        if pending {
            self.activity_mark(ui, at, 7., p);
        } else {
            icon(
                ui.painter(),
                Glyph::Shield,
                at,
                17.,
                if active { p.blue } else { p.muted },
            );
        }
        text(
            ui.painter(),
            r.left_center() + vec2(27., 0.),
            Align2::LEFT_CENTER,
            tr!(compat_title),
            14.,
            true,
            p.ink,
        );
        let title = if active {
            tr!(compat_off)
        } else {
            tr!(compat_once)
        };
        let width = (measure(ui.painter(), title, 14., true) + 30.).max(82.);
        let enabled =
            !pending && mode != Mode::ElevatedApp && (active || available) && self.busy.is_none();
        let action = button(
            ui,
            rect(r.right() - width, r.top() + 2., width, 32.),
            title,
            None,
            Kind::Line,
            enabled,
            p,
        );
        if action.on_hover_text(tr!(compat_hint)).clicked() && enabled {
            self.error = self
                .app
                .set_compatibility(!active)
                .err()
                .map(|e| e.to_string())
                .unwrap_or_default();
        }
        ui.label(RichText::new(hint).font(font(13., false)).color(p.muted));
        ui.separator();
    }

    fn device_settings(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        // At minimum height keep two saved devices fully readable. Compact
        // only the gaps; leave the input, switch and stop targets intact.
        if ui.ctx().content_rect().height() < 590. {
            ui.spacing_mut().item_spacing.y = 3.;
        }
        let idle = s.role == "idle";
        heading(
            ui,
            tr!(computer_name),
            Glyph::Monitor,
            (!idle).then_some(tr!(stop_to_edit)),
            p,
        );
        let enter = field(ui, &mut self.name, tr!(device_name), idle);
        if idle
            && self.name != s.local.name
            && (action(ui, tr!(save_name), Some(Glyph::Check), Kind::Solid, true, p) || enter)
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
        heading(
            ui,
            tr!(saved_connections),
            Glyph::Link,
            Some(tr!(resume_tip)),
            p,
        );
        let prefs = self.app.continuity();
        #[cfg(feature = "ui-preview")]
        let prefs = preview::sample_choices(prefs);
        let (mut retry, mut launch) = (!prefs.no_retry, prefs.on_launch);
        let changed = switch(ui, tr!(retry_connection), Glyph::Retry, &mut retry, p);
        if (switch(ui, tr!(resume_connection), Glyph::Play, &mut launch, p) || changed)
            && let Err(e) = self.app.set_continuity(retry, launch)
        {
            self.error = e.to_string();
        }
        if prefs.views.values().any(|v| v.resume_pin.is_some()) {
            ui.separator();
            heading(
                ui,
                tr!(auto_previews),
                Glyph::Sync,
                Some(tr!(resume_privacy)),
                p,
            );
        }
        for (id, saved) in &prefs.views {
            if saved.resume_pin.is_none() {
                continue;
            }
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.), Sense::hover());
            let width = measure(ui.painter(), tr!(stop_auto), 14., true) + 46.;
            let name = fit(
                ui.painter(),
                &saved.name,
                font(14., true),
                r.width() - width - 12.,
            );
            text(
                ui.painter(),
                r.left_center() - vec2(0., 10.),
                Align2::LEFT_CENTER,
                name,
                14.,
                true,
                p.ink,
            );
            text(
                ui.painter(),
                r.left_center() + vec2(0., 10.),
                Align2::LEFT_CENTER,
                saved.mode.label(),
                13.,
                false,
                p.muted,
            );
            ui.interact(
                Rect::from_min_max(r.min, pos2(r.right() - width - 4., r.bottom())),
                ui.id().with(("resume-name", id)),
                Sense::hover(),
            )
            .on_hover_text(&saved.name);
            let stop = rect(r.right() - width, r.top() + 4., width, 36.);
            let revoke = ui
                .push_id(id, |ui| {
                    button(
                        ui,
                        stop,
                        tr!(stop_auto),
                        Some(Glyph::Stop),
                        Kind::Danger,
                        true,
                        p,
                    )
                    .on_hover_text(tr!(revoke_resume))
                    .clicked()
                })
                .inner;
            if revoke && let Err(e) = self.app.revoke_view(id) {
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
        heading(
            ui,
            tr!(security_details),
            Glyph::Shield,
            Some(tr!(network_trust_tip)),
            p,
        );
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
