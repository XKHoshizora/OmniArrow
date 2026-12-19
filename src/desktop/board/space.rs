//! Turn host-owned logical edges into device centres without stretching the
//! gaps to fill an ultrawide window. Prefer a stable origin while editing.
use super::*;
use crate::layout::{Position, Positions, UNIT};

pub(super) struct Space {
    origin: Pos2,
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
        } else if p.y == home.y {
            self.peer
        } else {
            // Keep the same width across rows until vertical space is tight.
            let height = self.vertical.y.min(self.peer.y);
            vec2(self.vertical.x.min(self.peer.x), height)
        };
        Rect::from_center_size(self.at(p), size * self.scale)
    }

    pub fn plus(&self, home: Position, slot: &links::Slot) -> Pos2 {
        self.at(home) + (slot.add - self.base.local.center()) * self.scale
    }
}

// Keep a straight path on the overlapping part of two offset edges. When
// glyphs are smaller than the logical display, join their nearest corners.
pub(super) fn endpoints(a: Rect, b: Rect, side: &str, os: (&str, &str)) -> (Pos2, Pos2) {
    let mut start = links::edge(a, side, os.0);
    let mut end = links::inward(b, side, os.1);
    let mid = a.center() + (b.center() - a.center()) * 0.5;
    let inner = |v: f32, l: f32, r: f32| v.clamp(l + 8., (r - 8.).max(l + 8.));
    if matches!(side, "left" | "right") {
        start.y = inner(mid.y, a.top(), a.bottom());
        end.y = inner(mid.y, b.top(), b.bottom());
    } else {
        start.x = inner(mid.x, a.left(), a.right());
        end.x = inner(mid.x, b.left(), b.right());
    }
    (start, end)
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
