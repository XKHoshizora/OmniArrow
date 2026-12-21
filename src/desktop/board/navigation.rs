//! The camera lives only in this window. Dragging a screen changes the
//! layout once on release; moving the camera never writes a configuration.
use super::{space::Space, *};

#[derive(Clone, Copy, Debug)]
struct View {
    origin: Pos2,
    scale: f32,
}

impl View {
    fn of(space: &Space) -> Self {
        Self {
            origin: space.origin,
            scale: space.scale,
        }
    }
    fn zoom(self, anchor: Pos2, scale: f32) -> Self {
        Self {
            origin: anchor + (self.origin - anchor) * (scale / self.scale),
            scale,
        }
    }
    fn apply(self, s: &mut Space) {
        s.transform(self.origin, self.scale)
    }
}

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
        self.view.map(|v| (v.origin, v.scale))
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
            focus: Some(0),
        });
    }
    pub(in crate::desktop) fn cancel(&mut self) {
        self.menu = None;
        self.pan = None;
    }

    pub(super) fn grid(r: Rect, p: Palette, origin: Pos2, scale: f32) -> Shape {
        // Keep the dot field legible during zoom. The same world point stays
        // under the cursor, including while a card pans along a window edge.
        let mut dots = Vec::new();
        let mut pitch = 22. * scale;
        while pitch < 15. {
            pitch *= 2.;
        }
        while pitch > 30. {
            pitch *= 0.5;
        }
        let mut y = r.top() + (origin.y - r.top()).rem_euclid(pitch);
        while y < r.bottom() {
            let mut x = r.left() + (origin.x - r.left()).rem_euclid(pitch);
            while x < r.right() {
                dots.push(Shape::circle_filled(pos2(x, y), 1., p.grid));
                x += pitch;
            }
            y += pitch;
        }
        Shape::Vec(dots)
    }

    pub(super) fn reset(&mut self) {
        self.cancel();
        self.view = None;
        self.transition = None;
    }

    pub(super) fn freeze(&mut self, space: &Space) {
        self.view = Some(View::of(space));
        self.transition = None;
    }

    fn glide(&mut self, ui: &Ui, space: &Space, to: Option<View>, fit: View) {
        self.view = to;
        self.transition = (ui.style().animation_time > 0.)
            .then(|| (View::of(space), to.unwrap_or(fit), ui.input(|i| i.time)));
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
            if let Some(view) = self.view {
                let mut old = Space::fit(viewport(last), &s.positions);
                view.apply(&mut old);
                let pinned = old.position_at(viewport(last).center());
                let mut resized = Space::fit(viewport(area), &s.positions);
                resized.transform(resized.origin, view.scale);
                resized.origin += viewport(area).center() - resized.at(pinned);
                self.freeze(&resized);
            }
        }
        self.count = s.positions.len();
        self.past_area = Some(area);
        let fit = View::of(space);
        if let Some(view) = self.view {
            view.apply(space);
        }
        if let Some((a, b, since)) = self.transition {
            let t = ui.input(|i| ((i.time - since) / 0.18).clamp(0., 1.) as f32);
            if t >= 1. || ui.style().animation_time == 0. {
                self.transition = None;
            } else {
                let k = 1. - (1. - t).powi(4);
                space.transform(a.origin.lerp(b.origin, k), lerp(a.scale..=b.scale, k));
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
                let off = p - area.shrink(22.).clamp(p);
                if off.length_sq() > 0. {
                    let pixels = off * ui.input(|i| i.stable_dt.min(0.04)) * 12.;
                    space.origin -= pixels;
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
            self.pan = Some((start, View::of(space)));
        }
        if let Some((start, view)) = self.pan {
            if let Some(point) = pos {
                self.transition = None;
                space.origin = view.origin + (point - start);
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
            self.glide(ui, space, None, fit);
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
                let next = (space.scale * multiplier).clamp(fit.scale.min(0.25), 2.5);
                View::of(space).zoom(point, next).apply(space);
                self.freeze(space);
            }
        }
        false
    }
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
        let fit = View::of(&Space::fit(viewport(area), &s.positions));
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
        let percent = format!("{:.0}%", space.scale * 100.);
        for (index, (glyph, label, enabled)) in [
            (
                Some(Glyph::Minus),
                tr!(canvas_out),
                space.scale > fit.scale.min(0.25) + 0.0001,
            ),
            (None, tr!(canvas_actual), true),
            (Some(Glyph::Plus), tr!(canvas_in), space.scale < 2.50),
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
            let cur = View::of(space);
            let dest = match index {
                0 => Some(cur.zoom(
                    viewport(area).center(),
                    (space.scale / 1.2).max(fit.scale.min(0.25)),
                )),
                1 => Some(cur.zoom(viewport(area).center(), 1.)),
                2 => Some(cur.zoom(viewport(area).center(), (space.scale * 1.2).min(2.5))),
                3 => None,
                4 => Some(View {
                    origin: space.origin + (viewport(area).center() - space.at(s.positions[LOCAL])),
                    scale: space.scale,
                }),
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
            self.workspace.glide(ui, space, dest, fit);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pointer_anchor_survives_repeated_inverse_zoom() {
        let start = View {
            origin: pos2(-124., 210.),
            scale: 1.,
        };
        let anchor = pos2(450., 108.);
        let mut v = start;
        for factor in [1.2, 2.5, 0.25, 1.5, 0.6, 1.] {
            v = v.zoom(anchor, factor);
            assert!(((anchor - v.origin) / v.scale - (anchor - start.origin)).length() < 0.001);
        }
    }
}
