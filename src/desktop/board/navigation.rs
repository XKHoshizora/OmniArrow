//! The camera lives only in this window. Dragging a screen changes the
//! layout once on release; moving the camera never writes a configuration.
use super::{
    space::{Space, View},
    *,
};

#[derive(Default)]
pub(in crate::desktop) struct Workspace {
    view: Option<View>,
    transition: Option<(View, View, f64)>,
    past_area: Option<Rect>,
    count: usize,
    pan: Option<(Pos2, View)>,
    pub(super) menu: Option<actions::Menu>,
    pub(super) landed: Option<(String, f64)>,
}

impl Workspace {
    #[cfg(test)]
    pub(in crate::desktop) fn camera(&self) -> Option<(Pos2, f32)> {
        self.view.map(|v| (v.origin(), v.scale()))
    }

    #[cfg(test)]
    pub(in crate::desktop) fn active_menu(&self) -> Option<&str> {
        self.menu.as_ref().map(|menu| menu.id.as_str())
    }
    #[cfg(feature = "ui-preview")]
    pub(in crate::desktop) fn sample_menu(&mut self) {
        self.menu = Some(actions::Menu {
            id: "demo0".into(),
            opened: 0.,
            keyboard: true,
            selected: None,
        });
    }
    pub(in crate::desktop) fn cancel(&mut self) {
        self.menu = None;
        self.pan = None;
    }

    pub(super) fn grid(r: Rect, p: Palette, view: View) -> Shape {
        if !r.is_finite() || !r.is_positive() {
            return Shape::Noop;
        }
        let offset = view.origin() - r.min;
        if !offset.is_finite() {
            return Shape::Noop;
        }
        let pitch = grid_pitch(view);
        let start = r.min + vec2(offset.x.rem_euclid(pitch), offset.y.rem_euclid(pitch));
        let cols = ((r.right() - start.x) / pitch).ceil() as usize;
        let rows = ((r.bottom() - start.y) / pitch).ceil() as usize;
        // Even an 8K canvas at the smallest spacing fits this budget. Omit
        // decoration for oversized surfaces rather than stall a window event.
        let count = cols.saturating_mul(rows);
        if count == 0 || count > 262_144 {
            return Shape::Noop;
        }
        let mut dots = Vec::with_capacity(count);
        for row in 0..rows {
            let y = start.y + row as f32 * pitch;
            for col in 0..cols {
                let x = start.x + col as f32 * pitch;
                dots.push(Shape::circle_filled(pos2(x, y), 1., p.grid));
            }
        }
        Shape::Vec(dots)
    }

    pub(super) fn reset(&mut self) {
        self.cancel();
        self.view = None;
        self.transition = None;
    }

    pub(super) fn freeze(&mut self, space: &Space) {
        self.view = Some(space.view);
        self.transition = None;
    }

    fn glide(&mut self, ui: &Ui, space: &Space, to: Option<View>) {
        self.view = to;
        self.transition = (ui.style().animation_time > 0.)
            .then(|| (space.view, to.unwrap_or(space.fitted), ui.input(|i| i.time)));
        ui.ctx().request_repaint();
    }

    /// Freeze the transform during a drag. A later absolute pointer sample
    /// can then be inverted even if an outermost screen changes the bounds.
    pub(super) fn prepare(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        s: &Snapshot,
        space: &mut Space,
        dragging: bool,
        interactive: bool,
    ) -> bool {
        if self.count != s.positions.len() {
            self.reset();
        } else if let Some(last) = self.past_area
            && last != area
        {
            self.cancel();
            self.transition = None;
            if let Some(view) = self.view
                && let Some(mut old) = Space::fit(viewport(last), &s.positions)
            {
                old.view = view;
                let pinned = old.position_at(viewport(last).center());
                space.view = view;
                space.view = view.pan(viewport(area).center() - space.at(pinned));
                self.freeze(space);
            }
        }
        self.count = s.positions.len();
        self.past_area = Some(area);
        if let Some(view) = self.view {
            space.view = view;
        }
        if let Some((a, b, since)) = self.transition {
            let t = ui.input(|i| ((i.time - since) / 0.18).clamp(0., 1.) as f32);
            if t >= 1. || ui.style().animation_time == 0. {
                self.transition = None;
            } else {
                let k = 1. - (1. - t).powi(4);
                space.view = a.interpolate(b, k);
                ui.ctx().request_repaint();
            }
        }
        if !interactive {
            self.cancel();
            return false;
        }
        let background = ui.interact(
            area,
            ui.id().with("canvas-background"),
            Sense::click_and_drag(),
        );
        let pos = ui.input(|i| i.pointer.interact_pos());
        let hover = pos.is_some_and(|p| area.contains(p));
        let origin = ui.input(|i| i.pointer.press_origin());
        let escape = ui.input(|i| i.key_pressed(Key::Escape) || !i.focused);
        if escape {
            self.cancel();
            return false;
        }
        if self.menu.is_some() {
            return false;
        }
        if dragging {
            if let Some(p) = pos
                && hover
                && ui.input(|i| i.pointer.primary_down())
            {
                // Edge scroll while carrying a device. Never change its
                // logical position until the pointer is actually released.
                let inset = 22_f32.min(area.width() * 0.5).min(area.height() * 0.5);
                let off = p - area.shrink(inset).clamp(p);
                if off.length_sq() > 0. {
                    let pixels = off * ui.input(|i| i.stable_dt.min(0.04)) * 12.;
                    space.view = space.view.pan(-pixels);
                    self.freeze(space);
                    ui.ctx().request_repaint();
                }
            }
            return false;
        }
        let special = ui.input(|i| {
            i.pointer.button_pressed(PointerButton::Middle)
                || (i.pointer.primary_pressed() && i.key_down(Key::Space))
        });
        if self.pan.is_none()
            && (special || background.drag_started_by(PointerButton::Primary))
            && let Some(start) = origin.filter(|pt| area.contains(*pt))
        {
            self.pan = Some((start, space.view));
        }
        if let Some((start, view)) = self.pan {
            if let Some(point) = pos {
                self.transition = None;
                space.view = view.pan(point - start);
                self.freeze(space);
            }
            if !ui
                .input(|i| i.pointer.primary_down() || i.pointer.button_down(PointerButton::Middle))
            {
                self.pan = None;
            }
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            return true;
        }
        if background.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
        if background.double_clicked()
            || ui.input(|i| i.key_pressed(Key::F) && i.modifiers.is_none())
        {
            self.glide(ui, space, None);
        } else if hover && let Some(point) = pos {
            let multiplier = ui.input(|i| {
                let pinch = i.zoom_delta();
                if pinch != 1. {
                    pinch
                } else {
                    (i.raw_scroll_delta.y.clamp(-180., 180.) * 0.0028).exp()
                }
            });
            if multiplier.is_finite() && (multiplier - 1.).abs() > 0.0001 {
                let next = (space.view.scale() * multiplier)
                    .clamp(space.fitted.scale().min(0.25), View::MAX_ZOOM);
                space.view = space.view.zoom(point, next);
                self.freeze(space);
            }
        }
        false
    }
}

// Pick a power-of-two subdivision of the 22-point world grid. The result
// stays in [15, 30] without a loop that depends on floating-point progress.
fn grid_pitch(view: View) -> f32 {
    let raw = 22. * f64::from(view.scale());
    let level = if raw < 15. {
        (15. / raw).log2().ceil()
    } else if raw > 30. {
        (30. / raw).log2().floor()
    } else {
        return raw as f32;
    };
    (raw * level.exp2()) as f32
}

pub(super) fn viewport(mut area: Rect) -> Rect {
    area.max.y -= 48.;
    area
}

impl Window {
    pub(super) fn tools(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        s: &Snapshot,
        space: &Space,
        p: Palette,
    ) {
        if self.panel != Panel::Main || self.drag.is_some() || self.workspace.menu.is_some() {
            return;
        }
        let show_history = s.can_undo || s.can_redo;
        let size = if area.width() < 570. { 32. } else { 34. };
        let y = area.bottom() - size - 9.;
        let mut x = area.left() + 9.;
        let group = rect(x - 4., y - 4., size * 4. + 71., size + 8.);
        let painter = ui.painter().clone();
        painter.rect_filled(group, 12, p.surface);
        outline(&painter, group, 12, p.border);
        if show_history {
            let undo = rect(group.right() + 10., y - 4., size * 2. + 8., size + 8.);
            painter.rect_filled(undo, 12, p.surface);
            outline(&painter, undo, 12, p.border);
        }
        let active = ui.input(|i| i.focused);
        let cur = space.view;
        let minimum = space.fitted.scale().min(0.25);
        let percent = format!("{:.0}%", cur.scale() * 100.);
        for (index, (glyph, label, enabled)) in [
            (
                Some(Glyph::Minus),
                tr!(canvas_out),
                cur.scale() > minimum + 0.0001,
            ),
            (None, tr!(canvas_actual), true),
            (
                Some(Glyph::Plus),
                tr!(canvas_in),
                cur.scale() < View::MAX_ZOOM,
            ),
            (Some(Glyph::Scan), tr!(canvas_fit), true),
            (Some(Glyph::Locate), tr!(canvas_recenter), true),
            (Some(Glyph::Undo), tr!(canvas_undo), s.can_undo),
            (Some(Glyph::Redo), tr!(canvas_redo), s.can_redo),
        ]
        .into_iter()
        .enumerate()
        {
            if index == 5 {
                if !show_history {
                    break;
                }
                x = group.right() + 14.;
            } else if index == 3 {
                painter.vline(
                    x + 4.,
                    y + 6. ..=y + size - 6.,
                    Stroke::new(1_f32, p.border),
                );
                x += 8.;
            }
            let bounds = rect(x, y, if glyph.is_none() { 55. } else { size }, size);
            x = bounds.right();
            let resp = target(
                ui,
                bounds,
                ("canvas-control", index),
                label,
                enabled,
                Sense::click(),
            )
            .on_hover_text(label);
            let hot = (resp.hovered() || resp.has_focus()) && enabled;
            if hot {
                painter.rect_filled(bounds, 8, p.wash);
            }
            let col = if !enabled {
                tint(p.muted, p.surface, 0.58)
            } else if hot {
                p.blue
            } else {
                p.ink
            };
            if let Some(g) = glyph {
                icon(&painter, g, bounds.center(), 18., col);
            } else {
                text(
                    &painter,
                    bounds.center(),
                    Align2::CENTER_CENTER,
                    &percent,
                    13.,
                    true,
                    col,
                );
            }
            let shortcut = active
                && ui.input_mut(|i| match index {
                    0 => i.consume_key(Modifiers::COMMAND, Key::Minus),
                    1 => i.consume_key(Modifiers::COMMAND, Key::Num0),
                    2 => {
                        i.consume_key(Modifiers::COMMAND, Key::Plus)
                            || i.consume_key(Modifiers::COMMAND, Key::Equals)
                    }
                    4 => i.consume_key(Modifiers::NONE, Key::Home),
                    5 => !i.modifiers.shift && i.consume_key(Modifiers::COMMAND, Key::Z),
                    6 => {
                        i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
                            || i.consume_key(Modifiers::COMMAND, Key::Y)
                    }
                    _ => false,
                });
            if !enabled || !(resp.clicked() || shortcut) {
                continue;
            }
            let dest = match index {
                0 => Some(cur.zoom(viewport(area).center(), (cur.scale() / 1.2).max(minimum))),
                1 => Some(cur.zoom(viewport(area).center(), 1.)),
                2 => Some(cur.zoom(
                    viewport(area).center(),
                    (cur.scale() * 1.2).min(View::MAX_ZOOM),
                )),
                3 => None,
                4 => Some(cur.pan(viewport(area).center() - space.at(s.positions[LOCAL]))),
                _ => {
                    if self.simple(if index == 5 {
                        "undoLayout"
                    } else {
                        "redoLayout"
                    }) {
                        self.workspace.reset();
                    }
                    break;
                }
            };
            self.workspace.glide(ui, space, dest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_spacing_is_bounded_at_every_zoom() {
        for scale in [0.125, 0.25, 0.5, 1., 2.] {
            assert_eq!(grid_pitch(View::new(Pos2::ZERO, scale).unwrap()), 22.);
        }
        for exp in 0..255 {
            for mantissa in [1, 0x3fffff, 0x7fffff] {
                let scale = f32::from_bits((exp << 23) | mantissa);
                if let Some(view) = View::new(Pos2::ZERO, scale) {
                    assert!((15.0..=30.0).contains(&grid_pitch(view)));
                } else {
                    assert!(!scale.is_normal() || scale > View::MAX_ZOOM);
                }
            }
        }
    }

    #[test]
    fn grid_uses_finite_counts_even_when_float_addition_would_stall() {
        let p = Palette::new(false);
        let normal = rect(0., 0., 44., 44.);
        let large = pos2(1e10, 1e10);
        for area in [Rect::NOTHING, Rect::EVERYTHING, rect(0., 0., 1e8, 1e8)] {
            assert!(matches!(
                Workspace::grid(area, p, View::new(Pos2::ZERO, 1.).unwrap()),
                Shape::Noop
            ));
        }
        let dots = |r: Rect| match Workspace::grid(r, p, View::new(r.min, 1.).unwrap()) {
            Shape::Vec(v) => v.len(),
            _ => panic!("missing grid"),
        };
        assert_eq!(dots(normal), 4);
        assert_eq!(large.x + 22., large.x);
        assert_eq!(
            dots(Rect::from_min_size(large, Vec2::splat(1024.))),
            47 * 47
        );
    }

    #[test]
    fn pointer_anchor_survives_repeated_inverse_zoom() {
        let start = View::new(pos2(-124., 210.), 1.).unwrap();
        let anchor = pos2(450., 108.);
        let mut v = start;
        for factor in [1.2, 2.5, 0.25, 1.5, 0.6, 1.] {
            v = v.zoom(anchor, factor);
            assert!(
                ((anchor - v.origin()) / v.scale() - (anchor - start.origin())).length() < 0.001
            );
        }
    }
}
