//! Turn host-owned logical edges into device centres without stretching the
//! gaps to fill an ultrawide window. Prefer a stable origin while editing.
use super::*;
use crate::layout::{Link, Position, Positions, UNIT};

// The only transform shared by navigation, hit testing and painting. A view
// is invertible by construction. Bad pointer deltas or a transient scale
// cannot poison a later frame, including the saved camera and animation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct View {
    origin: Pos2,
    scale: f32,
}

impl View {
    pub const MAX_ZOOM: f32 = 2.5;

    pub fn new(origin: Pos2, scale: f32) -> Option<Self> {
        (origin.is_finite() && (f32::MIN_POSITIVE..=Self::MAX_ZOOM).contains(&scale))
            .then_some(Self { origin, scale })
    }

    pub fn origin(self) -> Pos2 {
        self.origin
    }

    pub fn scale(self) -> f32 {
        self.scale
    }

    pub fn pan(self, delta: Vec2) -> Self {
        Self::new(self.origin + delta, self.scale).unwrap_or(self)
    }

    pub fn zoom(self, anchor: Pos2, scale: f32) -> Self {
        let origin = anchor + (self.origin - anchor) * (scale / self.scale);
        Self::new(origin, scale).unwrap_or(self)
    }

    pub fn interpolate(self, to: Self, t: f32) -> Self {
        Self::new(
            self.origin.lerp(to.origin, t),
            lerp(self.scale..=to.scale, t),
        )
        .unwrap_or(self)
    }
}

pub(super) struct Space {
    pub view: View,
    pub fitted: View,
    pitch: Vec2,
    home: Vec2,
    peer: Vec2,
    vertical: Vec2,
    pub base: links::Layout,
}

impl Space {
    pub fn fit(area: Rect, positions: &Positions) -> Option<Self> {
        // The OS can report a tiny client area before it reports minimization.
        // An empty viewport has no camera transform, including during restore.
        let safe = Rect::from_min_max(area.min + vec2(9., 9.), area.max - vec2(9., 21.));
        if !safe.is_finite() || !safe.is_positive() {
            return None;
        }
        let base = links::layout(area);
        let center = base.local.center();
        let horizontal = base.slots[1].screen;
        let vertical = base.slots[3].screen;
        let pitch = vec2(
            horizontal.center().x - center.x,
            vertical.center().y - center.y,
        );
        if !pitch.is_finite() || pitch.x <= 0. || pitch.y <= 0. {
            return None;
        }
        let unit = View::new(center, 1.)?;
        let mut space = Self {
            view: unit,
            fitted: unit,
            pitch,
            home: base.local.size(),
            peer: horizontal.size(),
            vertical: vertical.size(),
            base,
        };
        let home = *positions.get(LOCAL)?;
        let bounds = positions.iter().fold(Rect::NOTHING, |bounds, (id, &at)| {
            bounds.union(space.screen(id, at, home))
        });
        let bounds = bounds.translate(-center.to_vec2());
        if !bounds.is_finite() || !bounds.is_positive() {
            return None;
        }
        let scale = (safe.width() / bounds.width())
            .min(safe.height() / bounds.height())
            .min(1.);
        let lower = safe.min - bounds.min.to_vec2() * scale;
        let upper = safe.max - bounds.max.to_vec2() * scale;
        space.fitted = View::new(center.max(lower).min(upper.max(lower)), scale)?;
        space.view = space.fitted;
        Some(space)
    }

    // Always derive the projection from the unscaled layout. Resizing or
    // zooming never needs to undo the previous scale.
    fn step(&self) -> Vec2 {
        self.pitch * self.view.scale
    }

    pub fn at(&self, p: Position) -> Pos2 {
        self.view.origin + self.step() * vec2(p.x as f32, p.y as f32) / UNIT as f32
    }

    pub fn position_at(&self, p: Pos2) -> Position {
        let v = (p - self.view.origin) / self.step() * UNIT as f32;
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
        Rect::from_center_size(self.at(p), size * self.view.scale)
    }

    pub fn plus(&self, home: Position, slot: &links::Slot) -> Pos2 {
        self.at(home) + (slot.add - self.base.local.center()) * self.view.scale
    }
}

// Use the centres of the actual crossing segments for the cable and
// illuminate precisely the part that will accept a crossing while dragging.
pub(super) fn ports(
    (a, a_os): (Rect, &str),
    (b, b_os): (Rect, &str),
    link: &Link,
    hint: Option<(&Painter, Color32)>,
) -> (Pos2, Pos2) {
    let from = link.side;
    let to = link.other(&link.b).1;
    let hint = hint.map(|(paint, color)| {
        // Fit both edit rails in the actual gap, including the stand.
        // Fixed offsets can cross one another when zoomed far out.
        let d = links::edge(b, to, b_os) - links::edge(a, from, a_os);
        let gap = if matches!(from, "left" | "right") {
            d.x
        } else {
            d.y
        };
        (paint, color, (gap.abs() * 0.2).min(5.))
    });
    (
        port(a, from, a_os, link.start.fractions(), hint),
        port(b, to, b_os, link.end.fractions(), hint),
    )
}

fn port(
    r: Rect,
    side: &str,
    os: &str,
    range: (f32, f32),
    hint: Option<(&Painter, Color32, f32)>,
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
    if let Some((c, color, gap)) = hint {
        let delta = match side {
            "left" => vec2(-gap, 0.),
            "right" => vec2(gap, 0.),
            "up" => vec2(0., -gap),
            _ => vec2(0., gap),
        };
        let a = at(range.0) + delta;
        let b = at(range.1) + delta;
        let axis = (b - a).normalized();
        let mid = a.lerp(b, 0.5);
        if a.distance(b) > 12. {
            // The rail locates the usable span. Keep the brightest point at
            // the actual port rather than underlining the entire screen.
            for sign in [-1., 1.] {
                let half = a.distance(b) * 0.5 - 2.;
                let edge = mid + sign * half * axis;
                c.line_segment([mid, edge], Stroke::new(2_f32, color.gamma_multiply(0.39)));
                c.line_segment(
                    [mid, mid + sign * half.min(9.) * axis],
                    Stroke::new(2_f32, color),
                );
                c.circle_filled(edge, 1.45, color.gamma_multiply(0.8));
            }
        }
        return mid;
    }
    at((range.0 + range.1) * 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_navigation_never_replaces_a_valid_camera() {
        let center = pos2(241., 160.);
        let view = View::new(center, 1.).unwrap();
        for scale in [0., -1., f32::NAN, f32::INFINITY, f32::from_bits(1), 3.] {
            assert!(View::new(center, scale).is_none());
            assert_eq!(view.zoom(center, scale), view);
        }
        assert_eq!(view.pan(vec2(f32::INFINITY, 0.)), view);
        assert_eq!(view.zoom(pos2(f32::NAN, 10.), 2.), view);
        assert_eq!(view.interpolate(view, f32::NAN), view);
    }

    #[test]
    fn collapsed_viewport_has_no_transform() {
        let home = Position::default();
        let map = Positions::from([
            (LOCAL.into(), home),
            ("left".into(), home.step("left")),
            ("below".into(), home.step("down")),
        ]);
        for area in [
            Rect::NOTHING,
            Rect::EVERYTHING,
            rect(0., 0., 0., 0.),
            rect(0., 0., -100., -40.),
            rect(0., 0., 18., 300.),
            rect(0., 0., 300., 30.),
            rect(0., 0., f32::NAN, 300.),
        ] {
            assert!(Space::fit(area, &map).is_none());
        }
        let space = Space::fit(rect(0., 0., 19., 31.), &map).unwrap();
        assert!(space.view.scale > 0. && space.view.scale.is_finite());
        for &position in map.values() {
            assert_eq!(space.position_at(space.at(position)), position);
        }
    }

    #[test]
    fn proposed_ports_never_reverse_in_a_narrow_gap() {
        let ctx = Context::default();
        let _ = ctx.run(RawInput::default(), |ctx| {
            for side in SIDES {
                let home = Position::default();
                let other = home.step(side);
                let map = Positions::from([(LOCAL.into(), home), ("peer".into(), other)]);
                let routes = crate::layout::Routes::from(&map, |_| true);
                for scale in [0.05, 0.25, 0.5, 1., 2.5] {
                    let mut space = Space::fit(rect(0., 0., 508., 318.), &map).unwrap();
                    space.view = View::new(space.view.origin, scale).unwrap();
                    let a = (space.screen(LOCAL, home, home), "Windows");
                    let b = (space.screen("peer", other, home), "Linux");
                    let link = &routes.links[0];
                    let (u, v) = ports(a, b, link, None);
                    let (x, y) = ports(a, b, link, Some((&ctx.debug_painter(), Color32::BLUE)));
                    assert!((v - u).dot(y - x) > 0.);
                    assert!(x.distance(y) >= 0.59 * u.distance(v));
                }
            }
        });
    }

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
                    let space = Space::fit(area, &map).unwrap();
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
