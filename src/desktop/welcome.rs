//! First launch steers into the ordinary, permission-checked connection flow.
//! No discovery, listener, pairing approval or screen access is started here.
use super::{
    dialogs::{action, note},
    *,
};
use crate::i18n::Language;

impl Window {
    pub(super) fn guide_back(&mut self, ui: &mut Ui, p: Palette) -> bool {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::hover());
        let back = rect(r.left(), r.top(), 95., r.height());
        let res = button(ui, back, tr!(back), Some(Glyph::Left), Kind::Quiet, true, p)
            .on_hover_text(tr!(change_role));
        let at = rect(back.right() + 16., r.top(), r.width() - 111., r.height());
        progress(ui, at, 1, p);
        res.clicked()
    }

    pub(super) fn guide_progress(&self, ui: &mut Ui, step: usize, p: Palette) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 27.), Sense::hover());
        progress(ui, r, step, p);
    }

    pub(super) fn offer_quick_start(&mut self) {
        let s = self.app.snapshot();
        if !self.prefs.guide_done
            && s.role == "idle"
            && s.hosts.is_empty()
            && s.devices.is_empty()
            && !self.path.with_file_name("device-v1.json").exists()
        {
            self.panel = Panel::Welcome;
        }
    }

    pub(super) fn finish_guide(&mut self) {
        if !self.prefs.guide_done {
            self.save(Preferences {
                guide_done: true,
                ..self.prefs
            });
        }
        self.guided = false;
        self.guiding_connection = false;
    }

    pub(super) fn first_connection_hint(&mut self, ctx: &Context, s: &Snapshot) {
        if !self.guiding_connection || self.panel != Panel::Main {
            return;
        }
        let msg = if let Some(d) = s.controller.as_ref().filter(|_| s.ready) {
            tr!(receiver_success, d.name)
        } else if s.role == "host"
            && let Some(d) = s.devices.iter().find(|d| d.online && d.side == self.side)
        {
            let edge = match d.side.as_str() {
                "left" => tr!(edge_left),
                "up" => tr!(edge_top),
                "down" => tr!(edge_bottom),
                _ => tr!(edge_right),
            };
            format!("{}  {}", tr!(try_cross, edge, d.name), tr!(quick_return))
        } else {
            if s.role == "idle"
                || (s.remaining == 0
                    && s.role == "host"
                    && s.pair.is_none()
                    && !s.problem.is_empty())
            {
                self.finish_guide();
            }
            return;
        };
        self.finish_guide();
        self.notice = Some((
            format!("{} · {msg}", tr!(first_connected)),
            ctx.input(|i| i.time) + 12.,
        ));
        ctx.request_repaint_after(Duration::from_secs(12));
    }

    pub(super) fn language_picker(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        let values = [Language::System, Language::Zh, Language::En, Language::Ja];
        let index = values.iter().position(|v| *v == s.language).unwrap_or(0);
        if let Some(next) = segments(
            ui,
            "language",
            &values.map(Language::label),
            index,
            p,
            |i, active| language_font(values[i], active),
        ) && self.command(Command {
            action: "language".into(),
            language: Some(values[next]),
            ..Default::default()
        }) {
            if let Some(shell) = &self._shell {
                shell.refresh_language();
            }
            self.notice = None;
            fonts(ui.ctx());
            ui.ctx().request_repaint();
        }
    }

    // Reuse the screen artwork and actual app mark. The two icons illustrate
    // the two roles only. No device, connection or successful trust is implied.
    fn welcome_art(&self, ui: &mut Ui, p: Palette) {
        let h = if ui.ctx().content_rect().height() < 630. {
            68.
        } else {
            95.
        };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
        let painter = ui.painter();
        let mid = r.center();
        let w = h * 1.37;
        for (n, kind) in [0usize, 3].into_iter().enumerate() {
            let at = mid + vec2((w * 0.5 + 25.) * if n == 0 { -1. } else { 1. }, -2.);
            let screen = Rect::from_center_size(at, vec2(w, h * 0.78));
            let texture = self.wallpaper[kind].get_or_init(|| {
                ui.ctx().load_texture(
                    format!("wallpaper-{kind}"),
                    wallpaper(kind),
                    TextureOptions::LINEAR,
                )
            });
            let base = tint(p.muted, p.surface, 0.46);
            if n == 0 {
                painter.rect_filled(
                    Rect::from_center_size(screen.center_bottom(), vec2(w * 0.15, 12.)),
                    1,
                    base,
                );
                painter.rect_filled(
                    Rect::from_center_size(
                        screen.center_bottom() + vec2(0., 6.),
                        vec2(w * 0.42, 3.),
                    ),
                    2,
                    base,
                );
            } else {
                painter.rect_filled(
                    Rect::from_center_size(screen.center_bottom(), vec2(w + 10., 4.)),
                    2,
                    base,
                );
            }
            painter.rect_filled(screen, 7, hex(0x1a263d));
            Image::new((texture.id(), screen.size()))
                .corner_radius(5)
                .paint_at(ui, screen.shrink(3.));
            icon(
                painter,
                if n == 0 {
                    Glyph::Keyboard
                } else {
                    Glyph::Pointer
                },
                at,
                h * 0.29,
                Color32::WHITE,
            );
        }
        icon(painter, Glyph::Link, mid, 21., p.blue);
    }

    pub(super) fn welcome(&mut self, ui: &mut Ui, s: &Snapshot, p: Palette) {
        self.language_picker(ui, s, p);
        self.welcome_art(ui, p);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(tr!(choose_role))
                    .font(font(20., true))
                    .color(p.ink),
            );
            note(ui, tr!(same_lan), p);
        });
        ui.add_space(4.);
        if s.role != "idle" {
            note(ui, tr!(use_shared), p);
            if action(ui, tr!(done), None, Kind::Line, true, p) {
                self.dismiss();
            }
            return;
        }
        for (local, title, detail, glyph) in [
            (
                true,
                tr!(use_here),
                if s.devices.is_empty() {
                    tr!(use_here_tip)
                } else {
                    tr!(paired_here)
                },
                Glyph::Keyboard,
            ),
            (false, tr!(use_there), tr!(use_there_tip), Glyph::Monitor),
        ] {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 65.), Sense::hover());
            let response = target(
                ui,
                r,
                ("role", local),
                &format!("{title} · {detail}"),
                true,
                Sense::click(),
            );
            let hot = response.hovered() || response.has_focus();
            let painter = ui.painter();
            painter.rect_filled(r, 11, if hot { p.wash } else { p.surface });
            outline(painter, r, 11, if hot { p.blue } else { p.border });
            let tile = Rect::from_center_size(r.left_center() + vec2(33., 0.), Vec2::splat(38.));
            painter.rect_filled(tile, 10, if hot { p.surface } else { p.wash });
            icon(painter, glyph, tile.center(), 21., p.blue);
            text(
                painter,
                r.left_center() + vec2(65., -11.),
                Align2::LEFT_CENTER,
                title,
                15.,
                true,
                p.ink,
            );
            text(
                painter,
                r.left_center() + vec2(65., 12.),
                Align2::LEFT_CENTER,
                detail,
                13.,
                false,
                p.muted,
            );
            icon(
                painter,
                Glyph::Next,
                r.right_center() - vec2(23., 0.),
                17.,
                if hot { p.blue } else { p.muted },
            );
            if response.clicked() {
                self.finish_guide();
                self.guided = true;
                self.side.clear();
                self.navigate(
                    if !local {
                        Panel::Join
                    } else if s.devices.is_empty() {
                        Panel::Add
                    } else {
                        Panel::Host
                    },
                    s,
                );
                return;
            }
        }
        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.), Sense::hover());
        icon(
            ui.painter(),
            Glyph::Lock,
            row.left_center() + vec2(10., 0.),
            15.,
            p.muted,
        );
        text(
            ui.painter(),
            row.left_center() + vec2(25., 0.),
            Align2::LEFT_CENTER,
            tr!(network_safety),
            12.,
            false,
            p.muted,
        );
        let later = rect(row.right() - 128., row.top(), 128., row.height());
        if button(ui, later, tr!(skip), None, Kind::Quiet, true, p)
            .on_hover_text(tr!(later_hint))
            .clicked()
        {
            self.dismiss();
        }
    }
}

fn progress(ui: &Ui, r: Rect, step: usize, p: Palette) {
    let c = ui.painter();
    let w = r.width() / 3.;
    for (i, title) in [tr!(role_stage), tr!(connect_stage), tr!(verify_stage)]
        .into_iter()
        .enumerate()
    {
        let x = r.left() + i as f32 * w;
        let active = i <= step;
        let col = if active { p.blue } else { p.muted };
        let cell = rect(x, r.top(), w - 6., r.height());
        c.rect_filled(
            rect(x, cell.bottom() - 2., cell.width(), 2.),
            1,
            if active { p.blue } else { p.border },
        );
        text(
            c,
            cell.center() - vec2(0., 4.),
            Align2::CENTER_CENTER,
            title,
            12.,
            i == step,
            col,
        );
    }
}

// Stable control IDs survive a live locale change. Focus is distinct from selection.
pub(super) fn segments(
    ui: &mut Ui,
    id: &str,
    options: &[&str],
    selected: usize,
    p: Palette,
    face: impl Fn(usize, bool) -> FontId,
) -> Option<usize> {
    let (track, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::hover());
    let c = ui.painter().clone();
    c.rect_filled(track, 10, p.bg);
    outline(&c, track, 10, p.border);
    let width = (track.width() - 6.) / options.len() as f32;
    let mut picked = None;
    for (i, title) in options.iter().enumerate() {
        let b = rect(
            track.left() + 3. + i as f32 * width,
            track.top() + 3.,
            width,
            track.height() - 6.,
        );
        let res = button_response(ui, b, (id, i), title, true, Sense::click());
        let active = i == selected;
        res.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, true, active, *title));
        let b = b.shrink2(vec2(1., 0.));
        if active {
            c.rect_filled(b, 8, p.surface);
            outline(&c, b, 8, tint(p.blue, p.surface, 0.47));
        } else if res.hovered() {
            c.rect_filled(b, 8, p.wash);
        }
        c.text(
            b.center(),
            Align2::CENTER_CENTER,
            title,
            face(i, active),
            if active { p.blue } else { p.ink },
        );
        if res.has_focus() {
            outline(&c, b, 8, p.blue);
        }
        if res.clicked() && !active {
            picked = Some(i)
        }
    }
    picked
}
