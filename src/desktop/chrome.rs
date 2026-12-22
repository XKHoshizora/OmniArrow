//! The header has a single layout for painting and native hit testing.
use super::*;
#[cfg(target_os = "macos")]
pub(super) mod macos;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(super) use windows::{canvas_cursor, install};

#[cfg(not(target_os = "macos"))]
const BUTTON: f32 = 46.;

pub(super) fn header_height(height: f32) -> f32 {
    if height < 620. { 60. } else { 68. }
}

pub(super) fn brand_center(ctx: &Context) -> f32 {
    if cfg!(target_os = "macos") && !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
        92. // Leave one gutter after the native zoom button.
    } else {
        40.
    }
}

#[derive(Clone, Copy)]
struct Bar {
    drag_end: f32,
    height: f32,
}

impl Bar {
    fn layout(r: Rect, idle: bool, modal: bool) -> (Self, f32) {
        #[cfg(target_os = "macos")]
        let right = r.right() - 22.;
        #[cfg(not(target_os = "macos"))]
        let right = r.right() - 3. * BUTTON - 22.;
        // Even the widest modal leaves the left end of the bar exposed.
        let drag_end = if modal {
            142.
        } else {
            right - if idle { 300. } else { 174. }
        };
        (
            Self {
                drag_end,
                height: r.height(),
            },
            right,
        )
    }
}

impl Window {
    pub(super) fn window_chrome(&mut self, ui: &mut Ui, r: Rect, idle: bool, p: Palette) -> f32 {
        let (bar, right) = Bar::layout(r, idle, self.panel != Panel::Main);
        #[cfg(windows)]
        let native = windows::update(ui.ctx(), bar);
        #[cfg(not(windows))]
        let native = false;
        let zoomed = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        if !native {
            // AppKit owns the traffic lights, the native title strip and
            // full-screen Spaces. Allow dragging the rest of the header too.
            let left = if cfg!(target_os = "macos") { 74. } else { 6. };
            let grip = rect(left, 6., bar.drag_end - left, bar.height - 6.);
            let drag = ui.interact(grip, ui.id().with("window-drag"), Sense::click_and_drag());
            if drag.double_clicked() {
                ui.ctx()
                    .send_viewport_cmd(ViewportCommand::Maximized(!zoomed));
            } else if drag.drag_started_by(PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
            }
        }
        #[cfg(target_os = "macos")]
        let _ = p;
        #[cfg(not(target_os = "macos"))]
        {
            if !native && !zoomed {
                resize(ui.ctx());
            }
            self.caption_buttons(ui, r, zoomed, p);
        }
        right
    }

    #[cfg(not(target_os = "macos"))]
    fn caption_buttons(&mut self, ui: &mut Ui, r: Rect, zoomed: bool, p: Palette) {
        let x = r.right() - 3. * BUTTON;
        let y = r.center().y;
        let paint = ui.painter().clone();
        paint.vline(x - 8., y - 10. ..=y + 10., Stroke::new(1.0_f32, p.border));
        let names = [
            tr!(minimize),
            if zoomed { tr!(restore) } else { tr!(maximize) },
            tr!(close_window),
        ];
        for (index, name) in names.into_iter().enumerate() {
            let cell = rect(x + index as f32 * BUTTON, 0., BUTTON, r.height() - 1.);
            let resp = ui.interact(cell, ui.id().with(("caption", index)), Sense::click());
            resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, name));
            let hot = resp.hovered();
            #[cfg(windows)]
            let hot = windows::hovered(index).unwrap_or(hot);
            let fg = if hot && index == 2 {
                Color32::WHITE
            } else {
                p.ink
            };
            let bg = if !hot {
                p.surface
            } else if index == 2 {
                hex(0xc42b36)
            } else {
                tint(p.ink, p.surface, 0.90)
            };
            if hot {
                paint.rect_filled(cell, 0, bg);
            }
            if resp.has_focus() {
                outline(&paint, cell.shrink(5.), 6, p.blue);
            }
            let center = cell.center();
            let stroke = Stroke::new(1.12_f32, fg);
            let square = |center| Rect::from_center_size(center, Vec2::splat(10.));
            match index {
                0 => {
                    paint.hline(center.x - 5.5..=center.x + 5.5, center.y, stroke);
                }
                1 if zoomed => {
                    for center in [center + vec2(1.3, -1.3), center + vec2(-1.3, 1.3)] {
                        paint.rect(square(center), 2, bg, stroke, StrokeKind::Inside);
                    }
                }
                1 => {
                    paint.rect_stroke(square(center).expand(0.5), 2, stroke, StrokeKind::Inside);
                }
                _ => {
                    for x in [-5., 5.] {
                        paint.line_segment([center - vec2(x, 5.), center + vec2(x, 5.)], stroke);
                    }
                }
            }
            if resp.clicked() {
                match index {
                    0 => ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true)),
                    1 => ui
                        .ctx()
                        .send_viewport_cmd(ViewportCommand::Maximized(!zoomed)),
                    _ if self.prefs.close == CloseChoice::Quit => self.quit(ui.ctx()),
                    _ => self.close_request(ui.ctx()),
                }
            }
        }
    }
}

// X11 and the fallback path when a Windows subclass could not be installed.
#[cfg(not(target_os = "macos"))]
fn resize(ctx: &Context) {
    use ResizeDirection::*;
    let Some(pos) = ctx.pointer_hover_pos() else {
        return;
    };
    let r = ctx.content_rect();
    let x = if pos.x <= r.left() + 5. {
        -1
    } else if pos.x >= r.right() - 5. {
        1
    } else {
        0
    };
    let y = if pos.y <= r.top() + 5. {
        -1
    } else if pos.y >= r.bottom() - 5. {
        1
    } else {
        0
    };
    let (direction, cursor) = match (x, y) {
        (-1, -1) => (NorthWest, CursorIcon::ResizeNwSe),
        (1, -1) => (NorthEast, CursorIcon::ResizeNeSw),
        (-1, 1) => (SouthWest, CursorIcon::ResizeNeSw),
        (1, 1) => (SouthEast, CursorIcon::ResizeNwSe),
        (0, -1) => (North, CursorIcon::ResizeVertical),
        (0, 1) => (South, CursorIcon::ResizeVertical),
        (-1, 0) => (West, CursorIcon::ResizeHorizontal),
        (1, 0) => (East, CursorIcon::ResizeHorizontal),
        _ => return,
    };
    ctx.set_cursor_icon(cursor);
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_keeps_controls_and_modal_out_of_drag_strip() {
        for width in [840., 1100., 1920.] {
            for idle in [false, true] {
                let r = rect(0., 0., width, 60.);
                let (bar, right) = Bar::layout(r, idle, false);
                assert!(bar.drag_end < right - if idle { 294. } else { 168. });
                assert!(bar.drag_end >= 350.);
                assert!(Bar::layout(r, idle, true).0.drag_end < (width - 496.) * 0.5);
            }
        }
    }
}
