use super::*;
use std::sync::Arc;

pub(super) fn hex(n: u32) -> Color32 {
    Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
pub(super) fn tint(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0., 1.)).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}
#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub bg: Color32,
    pub surface: Color32,
    pub border: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub blue: Color32,
    pub wash: Color32,
    pub grid: Color32,
    pub green: Color32,
    pub red: Color32,
    pub dark: bool,
}
impl Palette {
    pub fn new(dark: bool) -> Self {
        let c = |light, dim| hex(if dark { dim } else { light });
        Self {
            dark,
            bg: c(0xf6f8fc, 0x11151d),
            surface: c(0xffffff, 0x1a202b),
            border: c(0xdfe5ee, 0x303b4b),
            ink: c(0x16223a, 0xf1f5fc),
            muted: c(0x586981, 0xa8b7cc),
            blue: c(0x1959eb, 0x87b1ff),
            wash: c(0xebf2ff, 0x203456),
            grid: c(0xd8e0ed, 0x273142),
            green: c(0x078263, 0x56dbac),
            red: c(0xc13844, 0xff929b),
        }
    }
}
pub(super) fn skin(ctx: &Context, dark: bool) {
    let p = Palette::new(dark);
    ctx.send_viewport_cmd(ViewportCommand::SetTheme(if dark {
        SystemTheme::Dark
    } else {
        SystemTheme::Light
    }));
    let mut visuals = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    visuals.override_text_color = Some(p.ink);
    visuals.panel_fill = p.surface;
    visuals.window_fill = p.surface;
    visuals.extreme_bg_color = p.bg;
    visuals.hyperlink_color = p.blue;
    visuals.widgets.inactive.bg_fill = p.surface;
    visuals.widgets.inactive.fg_stroke.color = p.ink;
    visuals.widgets.noninteractive.bg_stroke.color = p.border;
    visuals.window_stroke = Stroke::new(1.0_f32, p.border);
    visuals.selection.bg_fill = p.wash;
    visuals.selection.stroke = Stroke::new(1.5f32, p.blue);
    visuals.widgets.inactive.weak_bg_fill = p.bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, tint(p.border, p.muted, 0.35));
    visuals.widgets.hovered.weak_bg_fill = p.wash;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.blue);
    for w in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(9);
    }
    visuals.widgets.active.bg_stroke = Stroke::new(1.5_f32, p.blue);
    visuals.widgets.active.fg_stroke.color = p.blue;
    visuals.widgets.hovered.bg_fill = p.wash;
    visuals.widgets.active.weak_bg_fill = p.wash;
    visuals.window_corner_radius = CornerRadius::same(10);
    ctx.set_visuals(visuals);
    ctx.style_mut(|s| {
        s.spacing.item_spacing = vec2(8., 8.);
        s.spacing.button_padding = vec2(12., 7.);
        s.spacing.interact_size = vec2(36., 36.);
        s.spacing.scroll.bar_width = 7.;
        s.spacing.icon_width = 17.;
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(15.));
        s.text_styles
            .insert(TextStyle::Small, FontId::proportional(13.));
        s.animation_time = 0.14;
    });
}

fn semibold() -> FontFamily {
    FontFamily::Name("Interface Strong".into())
}
pub fn font(size: f32, bold: bool) -> FontId {
    FontId::new(
        size,
        if bold {
            semibold()
        } else {
            FontFamily::Proportional
        },
    )
}
pub(super) fn fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    let mut regular = Vec::new();
    let mut heavy = Vec::new();
    let mut add = |name: &str, files: &[&str], list: &mut Vec<String>| {
        for file in files {
            if let Ok(data) = std::fs::read(file) {
                defs.font_data
                    .insert(name.into(), Arc::new(FontData::from_owned(data)));
                list.push(name.to_string());
                break;
            }
        }
    };
    #[cfg(windows)]
    {
        let root = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
        let win = |name: &str| format!("{root}\\Fonts\\{name}");
        add("Segoe UI", &[&win("segoeui.ttf")], &mut regular);
        add(
            "Segoe UI Semibold",
            &[&win("seguisb.ttf"), &win("segoeuib.ttf")],
            &mut heavy,
        );
        add(
            "YaHei",
            &[&win("msyh.ttc"), &win("simhei.ttf"), &win("simsun.ttc")],
            &mut regular,
        );
        add("YaHei Bold", &[&win("msyhbd.ttc")], &mut heavy);
    }
    #[cfg(target_os = "macos")]
    {
        add(
            "System",
            &["/System/Library/Fonts/Helvetica.ttc"],
            &mut regular,
        );
        add(
            "Chinese",
            &[
                "/System/Library/Fonts/PingFang.ttc",
                "/System/Library/Fonts/STHeiti Light.ttc",
                "/System/Library/Fonts/Hiragino Sans GB.ttc",
            ],
            &mut regular,
        );
        add(
            "Chinese Bold",
            &["/System/Library/Fonts/STHeiti Medium.ttc"],
            &mut heavy,
        );
    }
    #[cfg(target_os = "linux")]
    {
        add(
            "Interface",
            &[
                "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            ],
            &mut regular,
        );
        add(
            "Semibold",
            &[
                "/usr/share/fonts/truetype/inter/Inter-SemiBold.ttf",
                "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            ],
            &mut heavy,
        );
        let matched = std::process::Command::new("fc-match")
            .args(["-f", "%{file}", "sans-serif:lang=zh-cn"])
            .output()
            .ok()
            .and_then(|out| String::from_utf8(out.stdout).ok())
            .unwrap_or_default();
        add(
            "CJK",
            &[
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
                "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
                matched.trim(),
            ],
            &mut regular,
        );
        add(
            "Bold CJK",
            &["/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc"],
            &mut heavy,
        );
    }
    regular.extend(defs.families[&FontFamily::Proportional].clone());
    heavy.extend(regular.iter().cloned());
    defs.families.insert(FontFamily::Proportional, regular);
    defs.families.insert(semibold(), heavy);
    ctx.set_fonts(defs);
    let brand = ctx.load_texture(
        "Omni Arrow pointer",
        ColorImage::from_rgba_premultiplied(
            [128, 128],
            include_bytes!("../../web/dist-native/brand.rgba"),
        ),
        TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(Id::new("brand"), brand));
    let atlas = ctx.load_texture(
        "Omni Arrow icons",
        ColorImage::from_rgba_premultiplied(
            [512, 384],
            include_bytes!("../../web/dist-native/symbols.rgba"),
        ),
        TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(Id::new("symbols"), atlas));
}

// The icon order matches web/icons.mjs. All assets are bundled at build time.
#[repr(usize)]
#[allow(dead_code)]
#[derive(Clone, Copy)]
pub enum Glyph {
    Plus,
    Settings,
    Play,
    Link,
    Mouse,
    Keyboard,
    Lock,
    Unlink,
    Down,
    Cross,
    Monitor,
    Laptop,
    Pointer,
    Click,
    Sync,
    Check,
    Stop,
    Pin,
    Home,
    Copy,
    Refresh,
    Network,
    Shield,
    Trash,
    Moon,
    Wallpaper,
    Power,
    Minus,
    Up,
    Right,
    Bottom,
    Left,
    Help,
    Checks,
    Wifi,
    Pencil,
    Next,
    Info,
    Undo,
    Dot,
    Grip,
    More,
    Layout,
    Warning,
    Plug,
    Logout,
    Cable,
    Minimize,
}
pub fn icon(p: &Painter, g: Glyph, center: Pos2, size: f32, col: Color32) {
    let i = g as usize;
    let tile = pos2((i % 8) as f32 / 8., (i / 8) as f32 / 6.);
    let uv = Rect::from_min_size(tile, vec2(1. / 8., 1. / 6.));
    if let Some(tex) = p
        .ctx()
        .data(|d| d.get_temp::<TextureHandle>(Id::new("symbols")))
    {
        p.image(
            tex.id(),
            Rect::from_center_size(center, Vec2::splat(size)),
            uv,
            col,
        );
    }
}
pub fn text(
    p: &Painter,
    at: Pos2,
    anchor: Align2,
    t: impl ToString,
    size: f32,
    bold: bool,
    c: Color32,
) -> Rect {
    p.text(at, anchor, t.to_string(), font(size, bold), c)
}
pub fn fit(p: &Painter, t: &str, f: FontId, width: f32) -> String {
    if p.layout_no_wrap(t.to_string(), f.clone(), Color32::WHITE)
        .size()
        .x
        <= width
    {
        return t.to_owned();
    }
    let mut s = t.to_string();
    while s.pop().is_some() {
        let cut = format!("{s}…");
        if p.layout_no_wrap(cut.clone(), f.clone(), Color32::WHITE)
            .size()
            .x
            <= width
        {
            return cut;
        }
    }
    String::new()
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos2(x, y), vec2(w, h))
}
pub fn outline(p: &Painter, r: Rect, radius: u8, color: Color32) {
    p.rect_stroke(r, radius, Stroke::new(1.0_f32, color), StrokeKind::Inside);
}
pub fn target(
    ui: &mut Ui,
    r: Rect,
    id: impl std::hash::Hash,
    name: &str,
    enabled: bool,
    sense: Sense,
) -> Response {
    let resp = ui.interact(
        r,
        ui.make_persistent_id(id),
        if enabled { sense } else { Sense::hover() },
    );
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, name));
    if resp.has_focus() {
        outline(ui.painter(), r.expand(3.), 10, hex(0x548bff));
    }
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Solid,
    Quiet,
    Line,
    Danger,
}
pub fn button(
    ui: &mut Ui,
    r: Rect,
    title: &str,
    mark: Option<Glyph>,
    kind: Kind,
    on: bool,
    p: Palette,
) -> Response {
    let accessible = if title.is_empty() {
        match mark {
            Some(Glyph::Settings) => "设置",
            Some(Glyph::Help) => "了解键盘跟随方式",
            Some(Glyph::Cross) => "关闭并返回",
            _ => title,
        }
    } else {
        title
    };
    let resp = target(
        ui,
        r,
        ("btn", title, r.min.x as i32, r.min.y as i32),
        accessible,
        on,
        Sense::click(),
    );
    let hot = on && resp.hovered();
    let down = resp.is_pointer_button_down_on();
    let (bg, fg) = match kind {
        Kind::Solid => (
            hex(if down {
                0x1240b8
            } else if hot {
                0x144bd9
            } else {
                0x205ef1
            }),
            Color32::WHITE,
        ),
        Kind::Danger => (
            if hot {
                tint(p.red, p.surface, 0.86)
            } else {
                Color32::TRANSPARENT
            },
            p.red,
        ),
        _ => (
            if hot {
                p.wash
            } else if kind == Kind::Quiet {
                Color32::TRANSPARENT
            } else {
                p.surface
            },
            if hot { p.blue } else { p.ink },
        ),
    };
    let canvas = ui.painter();
    let fg = if on {
        fg
    } else {
        tint(p.muted, p.surface, 0.36)
    };
    canvas.rect_filled(r, 9, if on { bg } else { p.bg });
    if kind == Kind::Line {
        outline(canvas, r, 9, if hot { p.blue } else { p.border });
    }
    let label_width = canvas
        .layout_no_wrap(title.into(), font(14., true), fg)
        .size()
        .x;
    let off = if mark.is_some() {
        if title.is_empty() { 0. } else { 12. }
    } else {
        0.
    };
    if let Some(g) = mark {
        let c = r.center() - vec2(if off == 0. { 0. } else { label_width / 2. + 4. }, 0.);
        icon(canvas, g, c, if title.is_empty() { 19. } else { 17. }, fg);
    }
    text(
        canvas,
        r.center() + vec2(off, 0.),
        Align2::CENTER_CENTER,
        title,
        14.,
        true,
        fg,
    );
    resp
}

pub fn wallpaper(kind: usize) -> ColorImage {
    // Calculate each fold once per column, only for screens actually shown.
    let (w, h) = (560, 316);
    let mut pixels = Vec::with_capacity(w * h);
    let colors = match kind {
        0 => [
            0x172d99, 0x358afa, 0x8ee5ff, 0x2547ed, 0x102aa3, 0x51c8ff, 0x244eee,
        ],
        1 => [
            0x264f69, 0x279eaa, 0xc1fff1, 0x098291, 0x054861, 0x69e4bc, 0x157f91,
        ],
        3 => [
            0x3a307f, 0x926bdd, 0xffc9ee, 0x8352c5, 0x41277c, 0xffadac, 0xa24cba,
        ],
        _ => [
            0x353e54, 0x687a93, 0xbfc9d9, 0x657890, 0x293954, 0x9eacbe, 0x485572,
        ],
    }
    .map(hex);
    let columns: Vec<_> = (0..w)
        .map(|i| {
            let x = i as f32 / w as f32;
            let ribbon = |a: f32, b: f32, c: f32| a + (b * x + c).sin() * 0.11 - x * 0.14;
            (
                x,
                ribbon(0.79, 5.7, 0.15),
                ribbon(0.90, 6.6, -0.6),
                ribbon(1.03, 7.6, -0.35),
            )
        })
        .collect();
    for j in 0..h {
        let y = j as f32 / h as f32;
        for &(x, a, b, d) in &columns {
            let mut col = tint(colors[0], colors[1], x * 0.98 + y * 0.73);
            if y > a {
                col = tint(colors[2], colors[3], (y - a) * 4.6 + (1. - x) * 0.24)
            }
            if y > b {
                col = tint(colors[3], colors[4], (y - b) * 3.8 + x * 0.26)
            }
            if y > d {
                col = tint(colors[5], colors[6], (y - d) * 4. + (1. - x) * 0.32)
            }
            // Keep the label legible over the brightest part of the ribbon.
            let strength = (1. - ((y - 0.53) / 0.43).powi(2)).clamp(0., 1.);
            let shade = strength * strength * (3. - 2. * strength) * (1. - (x - 0.5).powi(2) * 2.);
            pixels.push(tint(col, hex(0x0f1a41), shade * 0.53));
        }
    }
    ColorImage::new([w, h], pixels)
}
