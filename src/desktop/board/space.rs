//! Turn host-owned logical edges into device centres without stretching the
//! gaps to fill an ultrawide window. Prefer a stable origin while editing.
use super::*;
use crate::layout::{Position, Positions, UNIT};

pub(super) struct Space {
    pub(super) origin: Pos2,
    pitch: Vec2,
    home: Vec2,
    peer: Vec2,
    vertical: Vec2,
    pub scale: f32,
    pub base: links::Layout,
}

impl Space {
    pub fn fit(area: Rect, positions: &Positions) -> Self {
        let base = links::layout(area);
        let center = base.local.center();
        let horizontal = base.slots[1].screen;
        let vertical = base.slots[3].screen;
        let mut space = Self {
            origin: center,
            pitch: vec2(
                horizontal.center().x - center.x,
                vertical.center().y - center.y,
            ),
            home: base.local.size(),
            peer: horizontal.size(),
            vertical: vertical.size(),
            scale: 1.,
            base,
        };
        let home = positions[LOCAL];
        let bounds = positions.iter().fold(Rect::NOTHING, |bounds, (id, &at)| {
            bounds.union(space.screen(id, at, home))
        });
        let bounds = bounds.translate(-center.to_vec2());
        let safe = Rect::from_min_max(area.min + vec2(9., 9.), area.max - vec2(9., 21.));
        let scale = (safe.width() / bounds.width())
            .min(safe.height() / bounds.height())
            .min(1.);
        let lower = safe.min - bounds.min.to_vec2() * scale;
        let upper = safe.max - bounds.max.to_vec2() * scale;
        space.origin = center.max(lower).min(upper.max(lower));
        space.scale = scale;
        space.pitch *= scale;
        space
    }

    pub fn transform(&mut self, origin: Pos2, scale: f32) {
        self.origin = origin;
        self.pitch *= scale / self.scale;
        self.scale = scale;
    }
    pub fn at(&self, p: Position) -> Pos2 {
        self.origin + self.pitch * vec2(p.x as f32, p.y as f32) / UNIT as f32
    }

    pub fn position_at(&self, p: Pos2) -> Position {
        let v = (p - self.origin) / self.pitch * UNIT as f32;
        Position {
            x: v.x.round() as i32,
            y: v.y.round() as i32,
        }
    }

    pub fn screen(&self, id: &str, p: Position, home: Position) -> Rect {
        let size = if id == LOCAL {
            self.home
        } else {
            // Avoid a visible size jump on the first pixel of vertical drag.
            let amount = ((p.y - home.y).abs() as f32 / UNIT as f32).min(1.);
            self.peer + (self.vertical.min(self.peer) - self.peer) * amount
        };
        Rect::from_center_size(self.at(p), size * self.scale)
    }

    pub fn plus(&self, home: Position, slot: &links::Slot) -> Pos2 {
        self.at(home) + (slot.add - self.base.local.center()) * self.scale
    }
}

// Use the centres of the actual crossing segments for the cable and
// illuminate precisely the part that will accept a crossing while dragging.
pub(super) fn port(
    r: Rect,
    side: &str,
    os: &str,
    range: (f32, f32),
    hint: Option<(&Painter, Color32)>,
) -> Pos2 {
    let anchor = links::edge(r, side, os);
    let inset = 7_f32.min(r.height().min(r.width()) * 0.2);
    let at = |f| {
        if matches!(side, "left" | "right") {
            pos2(anchor.x, lerp(r.top() + inset..=r.bottom() - inset, f))
        } else {
            pos2(lerp(r.left() + inset..=r.right() - inset, f), anchor.y)
        }
    };
    if let Some((c, color)) = hint {
        let delta = match side {
            "left" => vec2(-5., 0.),
            "right" => vec2(5., 0.),
            "up" => vec2(0., -5.),
            _ => vec2(0., 5.),
        };
        let a = at(range.0) + delta;
        let b = at(range.1) + delta;
        let pad = (b - a).normalized() * 2.;
        if a.distance(b) > 6. {
            c.line_segment([a + pad, b - pad], Stroke::new(3_f32, color));
        }
    }
    at((range.0 + range.1) * 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn free_rows_fit_and_inverse_maps_when_resized() {
        for size in [vec2(508., 318.), vec2(732., 480.), vec2(2356., 896.)] {
            let area = Rect::from_min_size(pos2(16., 130.), size);
            for side in SIDES {
                let home = Position { x: -530, y: 280 };
                let mut map = Positions::from([(LOCAL.into(), home)]);
                let mut p = home;
                for n in 1..=5 {
                    p = p.step(side);
                    map.insert(n.to_string(), p);
                    let space = Space::fit(area, &map);
                    let mut previous = Vec::new();
                    for (key, &position) in &map {
                        let r = space.screen(key, position, home);
                        assert!(area.contains_rect(r.expand(5.)));
                        assert_eq!(space.position_at(r.center()), position);
                        assert!(previous.iter().all(|&v| !r.intersects(v)));
                        previous.push(r);
                    }
                }
            }
        }
    }
}
