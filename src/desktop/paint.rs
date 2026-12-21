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
/// Native animation preferences apply when creating or re-theming a window.
fn motion_allowed() -> bool {
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
        };
        let mut enabled = 1i32;
        // SAFETY: GETCLIENTAREAANIMATION writes one BOOL to the provided address.
        let read = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                std::ptr::addr_of_mut!(enabled).cast(),
                0,
            )
        };
        read == 0 || enabled != 0
    }
    #[cfg(target_os = "macos")]
    {
        !objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        true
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
    ctx.options_mut(|options| options.zoom_with_keyboard = false);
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
        s.animation_time = if motion_allowed() { 0.14 } else { 0. };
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
// epaint centers each face by its own ascent, descent and line gap.
// Measure a typical ideograph or capital relative to that box once at
// font load. An em-relative adjustment also works at fractional DPI.
fn aligned(mut data: FontData) -> FontData {
    if let Ok(face) = ttf_parser::Face::parse(&data.font, data.index) {
        let metrics = (f32::from(face.ascender()) + f32::from(face.descender())
            - f32::from(face.line_gap()))
            * 0.5;
        for sample in ["画面日本中文", "HLAN6"] {
            let mut centers = sample
                .chars()
                .filter_map(|c| {
                    let bounds = face.glyph_bounding_box(face.glyph_index(c)?)?;
                    Some((f32::from(bounds.y_min) + f32::from(bounds.y_max)) * 0.5)
                })
                .collect::<Vec<_>>();
            if centers.len() >= 3 {
                centers.sort_by(f32::total_cmp);
                let shift = (centers[centers.len() / 2] - metrics) / f32::from(face.units_per_em());
                data.tweak.y_offset_factor = shift.clamp(-0.4, 0.4);
                break;
            }
        }
    }
    data
}

const SC: &str = "OA Fallback SC";
const JP: &str = "OA Fallback JP";

// An endonym is one run, even when the selected language uses a
// different script. Every glyph in these two labels is bundled.
pub(super) fn language_font(language: crate::i18n::Language, active: bool) -> FontId {
    use crate::i18n::Language;
    match language {
        Language::Zh => FontId::new(13., FontFamily::Name(SC.into())),
        Language::Ja => FontId::new(13., FontFamily::Name(JP.into())),
        _ => font(13., active),
    }
}

fn fallback_fonts(defs: &mut FontDefinitions, regular: &mut Vec<String>, japanese: bool) {
    let sc = (SC, include_bytes!("../../locales/fonts/SC.ttf").as_slice());
    let jp = (JP, include_bytes!("../../locales/fonts/JP.ttf").as_slice());
    for (name, bytes) in if japanese { [jp, sc] } else { [sc, jp] } {
        defs.font_data
            .insert(name.into(), Arc::new(aligned(FontData::from_static(bytes))));
        defs.families
            .insert(FontFamily::Name(name.into()), vec![name.into()]);
        regular.push(name.into());
    }
}

#[cfg(test)]
#[test]
fn bundled_ui_subsets_cover_all_translated_cjk_text() {
    let ctx = Context::default();
    let mut defs = FontDefinitions::default();
    let mut fallbacks = Vec::new();
    fallback_fonts(&mut defs, &mut fallbacks, false);
    defs.families.insert(FontFamily::Proportional, fallbacks);
    ctx.set_fonts(defs);
    let _ = ctx.run(Default::default(), |ctx| {
        ctx.fonts_mut(|fonts| {
            for c in include_str!("../../locales/messages.json")
                .chars()
                .chain("简体中文日本語".chars())
                .filter(|c| *c as u32 >= 0x3000)
            {
                assert!(
                    fonts.has_glyph(&font(14., false), c),
                    "missing bundled UI glyph {c}"
                );
            }
        });
    });
}

// Font collections often contain a print face and several UI faces.
// egui centers each fallback's line box, including its line gap. Using
// face zero of YuGothM.ttc puts Japanese text ~0.35 em above Segoe UI.
// Select by family, as the face order varies across vendors.
fn ui_face(data: &[u8], japanese: bool) -> Option<u32> {
    use ttf_parser::{Face, fonts_in_collection, name_id};
    let count = fonts_in_collection(data).unwrap_or(1);
    Face::parse(data, 0).ok()?;
    if count > 1 {
        let noto = if japanese {
            "Noto Sans CJK JP"
        } else {
            "Noto Sans CJK SC"
        };
        for index in 0..count.min(32) {
            let Ok(face) = Face::parse(data, index) else {
                continue;
            };
            if face.names().into_iter().any(|entry| {
                matches!(entry.name_id, name_id::FAMILY | name_id::TYPOGRAPHIC_FAMILY)
                    && entry.to_string().is_some_and(|family| {
                        family == "Yu Gothic UI" || family == "Meiryo UI" || family == noto
                    })
            }) {
                return Some(index);
            }
        }
    }
    Some(0)
}

pub(super) fn fonts(ctx: &Context) {
    let mut defs = FontDefinitions::default();
    let japanese = crate::i18n::current() == crate::i18n::Language::Ja;
    let mut regular = Vec::new();
    let mut heavy = Vec::new();
    let mut add = |name: &str, files: &[&str], list: &mut Vec<String>| {
        for file in files {
            if let Ok(data) = std::fs::read(file)
                && let Some(index) = ui_face(&data, japanese)
            {
                let mut font = FontData::from_owned(data);
                font.index = index;
                defs.font_data.insert(name.into(), Arc::new(aligned(font)));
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
        if japanese {
            add(
                "Japanese UI",
                &[
                    &win("YuGothM.ttc"),
                    &win("meiryo.ttc"),
                    &win("msgothic.ttc"),
                ],
                &mut regular,
            );
            add(
                "Japanese UI Bold",
                &[&win("YuGothB.ttc"), &win("meiryob.ttc")],
                &mut heavy,
            );
        }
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
        if japanese {
            add(
                "Hiragino",
                &[
                    "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
                    "/System/Library/Fonts/ヒラギノ角ゴシック W4.ttc",
                ],
                &mut regular,
            );
            add(
                "Hiragino Bold",
                &["/System/Library/Fonts/ヒラギノ角ゴシック W6.ttc"],
                &mut heavy,
            );
        }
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
            .args([
                "-f",
                "%{file}",
                if japanese {
                    "sans-serif:lang=ja"
                } else {
                    "sans-serif:lang=zh-cn"
                },
            ])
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
    // A Latin-only installation still has to be able to show the language
    // selector. Keep platform faces first for user-defined device names.
    fallback_fonts(&mut defs, &mut regular, japanese);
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
            [512, SYMBOL_ROWS * 64],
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
    Scan,
    Redo,
    Pause,
    Move,
    Locate,
    Guide,
    Language,
    Activity,
    Window,
    Retry,
    Startup,
    Calendar,
}
pub(super) const SYMBOL_ROWS: usize =
    include_bytes!("../../web/dist-native/symbols.rgba").len() / (512 * 64 * 4);
pub fn icon(p: &Painter, g: Glyph, center: Pos2, size: f32, col: Color32) {
    let i = g as usize;
    let tile = pos2((i % 8) as f32 / 8., (i / 8) as f32 / SYMBOL_ROWS as f32);
    let uv = Rect::from_min_size(tile, vec2(1. / 8., 1. / SYMBOL_ROWS as f32));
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
pub fn measure(p: &Painter, label: &str, size: f32, bold: bool) -> f32 {
    p.layout_no_wrap(label.into(), font(size, bold), Color32::WHITE)
        .size()
        .x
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
    let resp = button_response(ui, r, id, name, enabled, sense);
    if resp.has_focus() {
        outline(ui.painter(), r.expand(3.), 10, hex(0x548bff));
    }
    resp
}

// Grouped controls resolve focus across all rows before painting a single ring.
pub fn button_response(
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
    if enabled {
        resp.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        resp
    }
}

// Every compact action keeps its full name for assistive technology. Pointer
// users can hover, keyboard users can Tab, and a touch on an info mark works too.
pub fn icon_action(ui: &mut Ui, r: Rect, glyph: Glyph, label: &str, p: Palette) -> Response {
    let res = button_response(
        ui,
        r,
        ("icon", glyph as usize, label),
        label,
        true,
        Sense::click(),
    );
    let focused = res.has_focus();
    let hot = res.hovered() || focused;
    if hot {
        ui.painter().rect_filled(r, 8, p.wash);
    }
    if focused {
        outline(ui.painter(), r, 8, p.blue);
    }
    icon(
        ui.painter(),
        glyph,
        r.center(),
        r.width().min(18.),
        if hot { p.blue } else { p.muted },
    );
    if (focused && !res.hovered() && !ui.input(|i| i.pointer.is_moving()))
        || res.clicked() && matches!(glyph, Glyph::Info)
    {
        res.show_tooltip_text(label);
        res
    } else {
        res.on_hover_text(label)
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
            Some(Glyph::Settings) => tr!(settings),
            Some(Glyph::Help) => tr!(learn_follow),
            Some(Glyph::Cross) => tr!(dismiss),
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
    let mut size = 14.;
    let mut label_width = measure(canvas, title, size, true);
    let space = (r.width() - 14.).max(0.);
    let mut mark = mark;
    if !title.is_empty() {
        let icon_width = if mark.is_some() { 24. } else { 0. };
        while size > 12.5 && label_width + icon_width > space {
            size -= 0.5;
            label_width = measure(canvas, title, size, true);
        }
        if label_width + icon_width > space {
            mark = None;
            size = if measure(canvas, title, 14., true) <= space {
                14.
            } else {
                size
            };
        }
    }
    let caption = fit(canvas, title, font(size, true), space);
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
        &caption,
        size,
        true,
        fg,
    );
    if caption != title {
        resp.on_hover_text(title)
    } else {
        resp
    }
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
