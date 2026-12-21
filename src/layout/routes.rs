//! One plan for pointer routing and the drag preview. Only online, enabled
//! screens take part while sharing. Camera coordinates never enter this plan.
use super::{Positions, UNIT};
use crate::router::LOCAL;
use std::collections::BTreeMap;

// Fixed-point fractions make opposite projections agree even at the corners
// of very large virtual desktops. The last segment owns the last pixel.
const FULL: i64 = 10_000;
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Span(i64, i64);
impl Span {
    pub fn fractions(self) -> (f32, f32) {
        (self.0 as f32 / FULL as f32, self.1 as f32 / FULL as f32)
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Link {
    pub a: String,
    pub b: String,
    pub side: &'static str,
    pub start: Span,
    pub end: Span,
}

impl Link {
    pub fn other(&self, id: &str) -> (&str, &'static str) {
        if self.a == id {
            (&self.b, self.side)
        } else {
            (&self.a, opposite(self.side))
        }
    }

    /// Pixel endpoints belong to the same gesture on the way back. Quantise
    /// only at the destination and leave a shared boundary to one neighbour.
    pub fn project(&self, from: &str, pixel: i32, src: i32, dst: i32) -> Option<i32> {
        let (s, d) = if self.a == from {
            (self.start, self.end)
        } else {
            (self.end, self.start)
        };
        let length = i64::from(src - 1).max(1);
        let x = i64::from(pixel.clamp(0, src - 1)) * FULL;
        if x < s.0 * length || (s.1 < FULL && x >= s.1 * length) {
            return None;
        }
        let width = length * (s.1 - s.0);
        let num = width * d.0 + (x - length * s.0) * (d.1 - d.0);
        let den = width * FULL;
        let limit = i64::from(dst - 1);
        let first = (d.0 * limit + FULL - 1) / FULL;
        let last = (d.1 * limit - i64::from(d.1 < FULL)) / FULL;
        let out = (num * limit + den / 2) / den;
        Some(out.clamp(first, last.max(first)) as i32)
    }
}

fn opposite(side: &str) -> &'static str {
    match side {
        "left" => "right",
        "right" => "left",
        "up" => "down",
        _ => "up",
    }
}

// Sorted by angle, then by the stable edge index. The bool identifies
// which endpoint owns this side.
type BorderEntry = (i64, usize, bool);
#[derive(Default)]
pub struct Routes {
    pub links: Vec<Link>,
    by_id: BTreeMap<String, Vec<usize>>,
}

impl Routes {
    pub fn from(map: &Positions, include: impl Fn(&str) -> bool) -> Self {
        let points: Vec<_> = map.iter().filter(|(id, _)| include(id)).collect();
        let mut graph = Self::default();
        let mut borders: BTreeMap<(&str, &str), Vec<BorderEntry>> = BTreeMap::new();
        for (i, &(a, &p)) in points.iter().enumerate() {
            for &(b, &q) in &points[i + 1..] {
                if p.overlaps(q) {
                    continue;
                }
                // Keep real seams. Otherwise use the Gabriel graph. A screen
                // inside the closed disc with diameter pq supplies a shorter
                // path. Thus rows don't skip neighbours, a right angle doesn't
                // grow a diagonal and arbitrarily distant groups stay joined.
                if p.edge(q).is_none()
                    && points.iter().any(|&(id, &v)| {
                        if id == a || id == b {
                            return false;
                        }
                        let disk = i64::from(v.x - p.x) * i64::from(v.x - q.x)
                            + i64::from(v.y - p.y) * i64::from(v.y - q.y);
                        if disk > 0 {
                            return false;
                        }
                        // A stack facing the same edge shares that edge even if
                        // one centre is inside the disc. Do not shortcut across
                        // the host, an exact corner, or an intermediate column.
                        let dx = (q.x - p.x).abs();
                        let dy = (q.y - p.y).abs();
                        let alongside = if dx > dy {
                            (v.x - p.x).abs().min((v.x - q.x).abs()) < UNIT / 2
                        } else {
                            (v.y - p.y).abs().min((v.y - q.y).abs()) < UNIT / 2
                        };
                        id == LOCAL || dx == dy || !alongside
                    })
                {
                    continue;
                }
                let n = graph.links.len();
                let side = p.direction(q);
                let (dx, dy) = (i64::from(q.x - p.x), i64::from(q.y - p.y));
                let slope = if dx.abs() >= dy.abs() {
                    dy * FULL / dx.abs()
                } else {
                    dx * FULL / dy.abs()
                };
                graph.links.push(Link {
                    a: a.clone(),
                    b: b.clone(),
                    side,
                    start: Span(0, FULL),
                    end: Span(0, FULL),
                });
                graph.by_id.entry(a.clone()).or_default().push(n);
                graph.by_id.entry(b.clone()).or_default().push(n);
                borders.entry((a, side)).or_default().push((slope, n, true));
                borders
                    .entry((b, opposite(side)))
                    .or_default()
                    .push((-slope, n, false));
            }
        }
        for entries in borders.values_mut() {
            entries.sort_unstable();
            let count = entries.len() as i64;
            let mut start = 0;
            for (i, &(slope, n, is_a)) in entries.iter().enumerate() {
                let span = if count == 1 {
                    // Honour vertical/horizontal offsets, but keep a usable
                    // quarter of the edge even on a perfect diagonal.
                    let shift = slope.clamp(-FULL * 3 / 4, FULL * 3 / 4);
                    Span(shift.max(0), FULL + shift.min(0))
                } else {
                    // Partition a shared side by angular midpoint. Reserve
                    // half a fair share even for nearly collinear neighbours.
                    let end = if let Some(&(next, ..)) = entries.get(i + 1) {
                        let min = FULL / (count * 2);
                        ((2 * FULL + slope + next) / 4)
                            .clamp(start + min, FULL - (count - i as i64 - 1) * min)
                    } else {
                        FULL
                    };
                    let span = Span(start, end);
                    start = end;
                    span
                };
                let link = &mut graph.links[n];
                if is_a {
                    link.start = span
                } else {
                    link.end = span
                }
            }
        }
        graph
    }
    pub fn at(&self, id: &str) -> impl Iterator<Item = &Link> {
        self.by_id
            .get(id)
            .into_iter()
            .flatten()
            .map(|&index| &self.links[index])
    }

    // Test if the disappearing peer was the only bridge to the pointer.
    pub fn reaches_without(&self, start: &str, end: &str, lost: &str) -> bool {
        let mut visit = vec![start];
        let mut i = 0;
        while i < visit.len() {
            let id = visit[i];
            if id == end {
                return true;
            }
            for link in self.at(id) {
                let (other, _) = link.other(id);
                if other != lost && !visit.contains(&other) {
                    visit.push(other);
                }
            }
            i += 1;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Position;

    fn plan(coords: &[(i32, i32)]) -> Routes {
        let mut m = Positions::from([(LOCAL.into(), Position::default())]);
        for (i, &(x, y)) in coords.iter().enumerate() {
            m.insert(i.to_string(), Position { x, y });
        }
        Routes::from(&m, |_| true)
    }

    #[test]
    fn distance_is_not_a_switch() {
        for x in [1000, 1001, 9200, 1_000_000] {
            for (dx, dy, side) in [
                (x, 0, "right"),
                (-x, 0, "left"),
                (0, x, "down"),
                (0, -x, "up"),
                (x, x, "right"),
            ] {
                let r = plan(&[(dx, dy)]);
                let link = r.at(LOCAL).next().unwrap();
                assert_eq!(link.other(LOCAL).1, side);
                let pixel = if dx == dy { 999 } else { 329 };
                let through = link.project(LOCAL, pixel, 1001, 1001).unwrap();
                assert_eq!(link.project("0", through, 1001, 1001), Some(pixel));
            }
        }
    }

    #[test]
    fn shared_side_has_one_owner_per_pixel_and_reverse_entry() {
        let r = plan(&[(4600, -1790), (4600, 350), (4600, 1740)]);
        let edge: Vec<_> = r.at(LOCAL).collect();
        assert_eq!(edge.len(), 3);
        let mut last = String::new();
        for pixel in 0..1080 {
            let valid: Vec<_> = edge
                .iter()
                .filter_map(|link| link.project(LOCAL, pixel, 1080, 900).map(|y| (link, y)))
                .collect();
            assert_eq!(valid.len(), 1);
            let (link, y) = valid[0];
            let (peer, side) = link.other(LOCAL);
            assert_eq!(side, "right");
            assert!(last.as_str() <= peer);
            last = peer.to_owned();
            let back = link.project(peer, y, 900, 1080).unwrap();
            assert!((back - pixel).abs() <= 1);
            assert!(link.project(LOCAL, back, 1080, 900).is_some());
        }
    }

    #[test]
    fn rows_and_right_angles_never_skip_a_screen() {
        let r = plan(&[(-6200, 0), (-3200, 0), (0, 1600), (0, 4500)]);
        assert_eq!(r.links.len(), 4);
        assert_eq!(r.at(LOCAL).count(), 2);
        for id in ["0", "1", "2", "3"] {
            assert!(r.reaches_without(LOCAL, id, ""));
        }
        assert!(!r.reaches_without(LOCAL, "3", "2"));
    }

    #[test]
    fn all_nonempty_subsets_stay_reachable_with_reciprocal_edges() {
        let coordinates = [
            (-1_000_000, 4000),
            (-2104, -579),
            (5000, -4000),
            (-3000, 2000),
            (0, -1020),
            (1390, -1822),
            (0, 1_000_000),
            (3300, 2780),
        ];
        for mask in 1..=255 {
            let chosen: Vec<_> = coordinates
                .iter()
                .enumerate()
                .filter_map(|(i, &p)| (mask & (1 << i) != 0).then_some(p))
                .collect();
            let r = plan(&chosen);
            for i in 0..chosen.len() {
                assert!(r.reaches_without(LOCAL, &i.to_string(), ""));
            }
            for e in &r.links {
                for id in [&e.a, &e.b] {
                    assert!(r.at(id).any(|other| std::ptr::eq(other, e)));
                    let span = if id == &e.a { e.start } else { e.end };
                    assert!(span.0 < span.1);
                    let p = (((span.0 + span.1) * 32767) / (2 * FULL)) as i32;
                    let y = e.project(id, p, 32768, 32768).unwrap();
                    let (peer, _) = e.other(id);
                    let back = e.project(peer, y, 32768, 32768).unwrap();
                    assert!((back - p).abs() <= 4);
                }
            }
        }
    }
}
