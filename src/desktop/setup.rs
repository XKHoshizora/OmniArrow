//! NSIS owns the transaction. One native window keeps focus, position, language
//! and theme across confirmation, work, retry and the actual outcome.
mod location;
mod session;
mod transition;
use super::*;
use crate::i18n::{self, Language};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::atomic::{AtomicI32, Ordering};
use transition::Phase;
use windows::Win32::Foundation::HWND;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Install,
    Update,
    Edit,
    Remove,
    Busy,
    Conflict,
    Failed,
    Ready,
    Updated,
    Removed,
}
impl Page {
    fn content(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Install => (tr!(setup_install), tr!(setup_intro), tr!(setup_go)),
            Self::Update => (tr!(setup_update), tr!(setup_keep), tr!(setup_upgrade)),
            Self::Edit => (tr!(setup_edit), tr!(setup_keep), tr!(setup_repair)),
            Self::Remove => (tr!(setup_remove), tr!(setup_remove_note), tr!(setup_delete)),
            Self::Busy => (tr!(setup_busy), tr!(setup_busy_help), tr!(setup_retry)),
            Self::Conflict => (tr!(setup_conflict), tr!(setup_conflict_help), tr!(done)),
            Self::Failed => (tr!(setup_error), tr!(setup_error_help), tr!(done)),
            Self::Ready => (tr!(setup_ready), tr!(setup_start), tr!(done)),
            Self::Updated => (tr!(setup_updated), tr!(setup_start), tr!(done)),
            Self::Removed => (tr!(setup_removed), tr!(setup_keep), tr!(done)),
        }
    }
    fn options(self) -> bool {
        matches!(self, Self::Install | Self::Update | Self::Edit)
    }
    fn success(self) -> bool {
        matches!(self, Self::Ready | Self::Updated | Self::Removed)
    }
}

pub fn run() -> Result<i32> {
    let mut args = std::env::args().skip(2);
    let page = match args.next().as_deref() {
        Some("install") => Page::Install,
        Some("update") => Page::Update,
        Some("edit") => Page::Edit,
        Some("remove") => Page::Remove,
        Some("busy") => Page::Busy,
        Some("conflict") => Page::Conflict,
        Some("failed") => Page::Failed,
        Some("updated") => Page::Updated,
        Some("ready") => Page::Ready,
        Some("removed") => Page::Removed,
        _ => anyhow::bail!("Invalid setup step"),
    };
    let flags = args.next().context("setup flags")?.parse::<u8>()?;
    let location = location::Location::new(args.next())?;
    let session = args.next().map(session::Session::connect).transpose()?;
    anyhow::ensure!(flags < 32 && args.next().is_none(), "Invalid setup options");
    let dir = crate::config::default_dir()?;
    i18n::initialize(&dir);
    match flags >> 3 {
        1 => i18n::setup_language(Language::Zh),
        2 => i18n::setup_language(Language::En),
        3 => i18n::setup_language(Language::Ja),
        _ => {}
    }
    let dark = Preferences::read(&dir.join("window-v1.json")).dark;
    let icon =
        eframe::icon_data::from_png_bytes(include_bytes!("../../web/dist-native/omniarrow.png"))
            .map_err(|e| anyhow::anyhow!(e.to_string()))?;
    let height = if page.options() { 540. } else { 412. };
    let viewport = ViewportBuilder::default()
        .with_title("Omni Arrow Setup")
        .with_app_id("org.omniarrow.setup")
        .with_inner_size([564., height])
        .with_icon(icon)
        .with_resizable(false)
        .with_decorations(false);
    let result = Arc::new(AtomicI32::new(0));
    let output = result.clone();
    eframe::run_native(
        "Omni Arrow Setup",
        eframe::NativeOptions {
            viewport,
            centered: true,
            ..Default::default()
        },
        Box::new(move |cc| {
            let ctx = &cc.egui_ctx;
            fonts(ctx);
            skin(ctx, dark);
            let screens = [0, 2].map(|i| {
                ctx.load_texture(format!("desktop{i}"), wallpaper(i), TextureOptions::LINEAR)
            });
            Ok(Box::new(Setup {
                page,
                operation: page,
                session,
                phase: Phase::Prompt,
                location,
                desktop: flags & 1 != 0,
                login: flags & 2 != 0,
                open: flags & 4 != 0,
                result: output,
                p: Palette::new(dark),
                screens,
            }))
        }),
    )
    .map_err(|e| anyhow::anyhow!(tr!(window_failed, e)))?;
    Ok(result.load(Ordering::Acquire))
}

struct Setup {
    page: Page,
    operation: Page,
    session: Option<session::Session>,
    phase: Phase,
    location: location::Location,
    desktop: bool,
    login: bool,
    open: bool,
    p: Palette,
    result: Arc<AtomicI32>,
    screens: [TextureHandle; 2],
}

impl Setup {
    fn header(&self, ui: &mut Ui, r: Rect) {
        let p = self.p;
        let drag = ui.interact(
            rect(0., 0., r.width() - 289., 58.),
            Id::new("drag"),
            Sense::drag(),
        );
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag)
        }
        if let Some(logo) = ui
            .ctx()
            .data(|d| d.get_temp::<TextureHandle>(Id::new("brand")))
        {
            ui.painter().image(
                logo.id(),
                rect(22., 16., 27., 27.),
                rect(0., 0., 1., 1.),
                Color32::WHITE,
            );
        }
        text(
            ui.painter(),
            pos2(58., 29.),
            Align2::LEFT_CENTER,
            "Omni Arrow",
            19.,
            true,
            p.ink,
        );
        let left = r.right() - 282.;
        let bar = rect(left, 13., 221., 32.);
        ui.painter().rect_filled(bar, 9, p.bg);
        outline(ui.painter(), bar, 9, p.border);
        for (n, lang) in [Language::Zh, Language::En, Language::Ja]
            .into_iter()
            .enumerate()
        {
            let b = rect(left + 3. + n as f32 * 72., 16., 71., 26.);
            let hit = target(ui, b, n, lang.label(), true, Sense::click());
            let selected = i18n::current() == lang;
            if selected || hit.hovered() {
                ui.painter()
                    .rect_filled(b, 7, if selected { p.surface } else { p.wash });
                if selected {
                    outline(ui.painter(), b, 7, tint(p.blue, p.surface, 0.45));
                }
            }
            text(
                ui.painter(),
                b.center(),
                Align2::CENTER_CENTER,
                lang.label(),
                13.,
                selected,
                if selected { p.blue } else { p.muted },
            );
            if hit.clicked() && !selected {
                i18n::setup_language(lang);
                fonts(ui.ctx());
                ui.ctx().request_repaint();
            }
        }
        if button(
            ui,
            rect(r.right() - 46., 12., 34., 34.),
            "",
            Some(Glyph::Cross),
            Kind::Quiet,
            !self.phase.working(),
            p,
        )
        .clicked()
        {
            ui.ctx().send_viewport_cmd(ViewportCommand::Close);
        }
    }

    // Same wallpapers, dot grid, screen stands and connection as the main canvas.
    fn illustration(&self, ui: &Ui, r: Rect) {
        let c = ui.painter();
        let p = self.p;
        c.rect_filled(r, 0, p.bg);
        for x in -16..=16 {
            for y in -3..=3 {
                c.circle_filled(
                    r.center() + vec2(x as f32 * 17., y as f32 * 17.),
                    1.,
                    p.grid,
                );
            }
        }
        for y in [r.top(), r.bottom()] {
            c.hline(r.x_range(), y, Stroke::new(1.0_f32, p.border));
        }
        let mid = r.center().y - 3.;
        let left = rect(r.center().x - 152., mid - 40., 137., 80.);
        let right = rect(r.center().x + 42., mid - 32., 106., 64.);
        let line = left.right()..=right.left();
        c.hline(
            line,
            mid,
            Stroke::new(2.0_f32, tint(p.surface, p.blue, 0.42)),
        );
        let t = if ui.style().animation_time > 0. {
            let now = ui.input(|i| i.time);
            if now < 1.25 {
                ui.ctx().request_repaint_after(Duration::from_millis(20));
            }
            self.phase.dot(now)
        } else {
            1.
        };
        let dot = pos2(
            left.right() + 8. + (right.left() - left.right() - 16.) * t,
            mid,
        );
        c.circle_filled(dot, 7., p.wash);
        c.circle_filled(dot, 4., p.blue);
        for (i, b) in [left, right].into_iter().enumerate() {
            if i == 0 {
                c.rect_filled(
                    rect(b.center().x - 11., b.bottom() - 1., 22., 9.),
                    1,
                    hex(0xaebbd0),
                );
                c.rect_filled(
                    rect(b.center().x - 26., b.bottom() + 7., 52., 3.),
                    2,
                    hex(0x95a5bb),
                );
            } else {
                c.rect_filled(
                    rect(b.left() - 5., b.bottom(), b.width() + 10., 3.),
                    2,
                    hex(0x95a5bb),
                );
            }
            c.rect_filled(b, 7, hex(0x192239));
            c.add(Shape::from(egui_image(self.screens[i].id(), b.shrink(3.))));
            icon(
                c,
                if i == 0 {
                    Glyph::Keyboard
                } else {
                    Glyph::Mouse
                },
                b.center(),
                23.,
                Color32::WHITE,
            );
        }
    }

    fn form(&mut self, ui: &mut Ui, owner: HWND) {
        let r = ui.max_rect();
        let p = self.p;
        let (heading, desc, cta) = self.page.content();
        let margin = 30.;
        let width = r.width() - 2. * margin;
        let title = fit(ui.painter(), heading, font(22., true), width - 87.);
        text(
            ui.painter(),
            pos2(margin, 221.),
            Align2::LEFT_CENTER,
            &title,
            22.,
            true,
            p.ink,
        );
        text(
            ui.painter(),
            pos2(r.right() - margin, 221.),
            Align2::RIGHT_CENTER,
            concat!("v", env!("CARGO_PKG_VERSION")),
            14.,
            false,
            p.muted,
        );
        ui.scope_builder(
            UiBuilder::new().max_rect(rect(margin, 243., width, r.height() - 318.)),
            |body| {
                body.spacing_mut().item_spacing.y = 2.;
                if self.location.error() {
                    body.colored_label(p.red, tr!(setup_path_error));
                } else if measure(body.painter(), desc, 14., false) > width && desc.contains('。')
                {
                    // Prefer the sentence boundary over an orphaned CJK ending.
                    for sentence in desc.split_inclusive('。') {
                        dialogs::note(body, sentence, p);
                    }
                } else {
                    dialogs::note(body, desc, p);
                }
                if self.page.options() {
                    body.add_space(13.);
                    let (line, _) = body.allocate_exact_size(vec2(width, 43.), Sense::hover());
                    self.location
                        .show(body, line, self.page == Page::Install, owner, p);
                    body.add_space(8.);
                    dialogs::toggle(body, tr!(setup_desktop), &mut self.desktop, p);
                    dialogs::toggle(body, tr!(setup_login), &mut self.login, p);
                    dialogs::toggle(body, tr!(setup_open), &mut self.open, p);
                } else if self.page == Page::Remove {
                    body.add_space(10.);
                    dialogs::note(body, tr!(setup_keep), p);
                }
            },
        );
        let y = r.bottom() - 62.;
        if self.page.options() {
            let tip = tr!(setup_here);
            text(
                ui.painter(),
                pos2(margin, y + 11.),
                Align2::LEFT_CENTER,
                tip,
                12.,
                false,
                p.muted,
            );
            text(
                ui.painter(),
                pos2(margin, y + 30.),
                Align2::LEFT_CENTER,
                tr!(setup_menu),
                12.,
                false,
                p.muted,
            );
        }
        let ok = rect(r.right() - margin - 146., y, 146., 42.);
        if self.page.options() || matches!(self.page, Page::Busy | Page::Remove) {
            let cancel = rect(ok.left() - 102., y, 92., 42.);
            if button(ui, cancel, tr!(cancel), None, Kind::Line, true, p).clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
        }
        let (kind, glyph) = match self.page {
            Page::Remove => (Kind::Danger, Glyph::Trash),
            Page::Busy | Page::Update | Page::Edit => (Kind::Solid, Glyph::Refresh),
            _ => (Kind::Solid, Glyph::Check),
        };
        if button(
            ui,
            ok,
            cta,
            Some(glyph),
            kind,
            !self.location.error() && !self.phase.working(),
            p,
        )
        .clicked()
        {
            if self.page == Page::Install && !self.location.confirm() {
                return;
            }
            let flags = 64
                | ((i18n::current() as i32) << 3)
                | i32::from(self.desktop)
                | (i32::from(self.login) << 1)
                | (i32::from(self.open) << 2);
            if let Some(session) = &self.session
                && (self.page.options() || matches!(self.page, Page::Busy | Page::Remove))
            {
                if session.confirm(flags).is_ok() {
                    self.phase = Phase::Working(ui.input(|i| i.time));
                } else {
                    self.page = Page::Failed;
                }
                ui.ctx().request_repaint();
            } else {
                self.result.store(flags, Ordering::Release);
                ui.ctx().send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
}

fn egui_image(texture: TextureId, bounds: Rect) -> eframe::egui::epaint::RectShape {
    eframe::egui::epaint::RectShape::filled(bounds, 4, Color32::WHITE)
        .with_texture(texture, rect(0., 0., 1., 1.))
}

impl eframe::App for Setup {
    fn update(&mut self, ctx: &Context, frame: &mut eframe::Frame) {
        let owner = match frame.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(handle)) => HWND(handle.hwnd.get() as *mut _),
            _ => HWND::default(),
        };
        if self.session.as_ref().is_some_and(|s| !s.alive()) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        if self.session.is_some() {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if self.phase.working() {
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            }
        } else if ctx.input(|i| i.key_pressed(Key::Escape)) {
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        CentralPanel::default()
            .frame(Frame::NONE.fill(self.p.surface))
            .show(ctx, |ui| self.content(ui, owner));
    }
}

mod registration;
pub use registration::sync_version;
pub(super) use registration::{login_enabled, set_login};
