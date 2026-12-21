//! One host-owned coordinate space for the editor and the input router.
//! A display spans UNIT on each axis. Pixel resolution only matters when
//! projecting a crossing from one border onto its peer.
use crate::router::{Device, LOCAL, SIDES};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const UNIT: i32 = 1000;
// A centreline can be missed by a little without implying a second exit.
// Express this in layout units so zoom, DPI and device resolution don't
// move the boundary. A quarter-width still leaves half for a deliberate fork.
const ALIGN_BAND: i32 = UNIT / 4;
const LIMIT: i32 = 1_000_000;
pub type Positions = BTreeMap<String, Position>;
mod routes;
pub use routes::{Link, Routes};

/// Store geometry alone. Editing history never restores permissions, network
/// sessions or forgotten devices. Mutate only after a successful config save.
#[derive(Default)]
pub struct History {
    undo: std::collections::VecDeque<Positions>,
    redo: Vec<Positions>,
}
impl History {
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn peek(&self, action: &str) -> Option<&Positions> {
        if action == "undoLayout" {
            self.undo.back()
        } else {
            self.redo.last()
        }
    }
    pub fn record(&mut self, action: &str, previous: Positions) {
        match action {
            "forget" => *self = Self::default(),
            "undoLayout" => {
                self.undo.pop_back();
                self.redo.push(previous);
            }
            _ => {
                if action == "redoLayout" {
                    self.redo.pop();
                } else {
                    self.redo.clear();
                }
                if self.undo.len() >= 32 {
                    self.undo.pop_front();
                }
                self.undo.push_back(previous)
            }
        }
    }
}

#[derive(Debug, Default, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

impl Position {
    pub fn valid(self) -> bool {
        (-LIMIT..=LIMIT).contains(&self.x) && (-LIMIT..=LIMIT).contains(&self.y)
    }

    // The two ends of a relative vector can be at opposite layout limits.
    // Check bounds before arithmetic on data received from a peer.
    pub fn valid_offset(self) -> bool {
        (-2 * LIMIT..=2 * LIMIT).contains(&self.x)
            && (-2 * LIMIT..=2 * LIMIT).contains(&self.y)
            && !self.overlaps(Self::default())
    }

    pub fn step(self, side: &str) -> Self {
        let (x, y) = match side {
            "left" => (-UNIT, 0),
            "right" => (UNIT, 0),
            "up" => (0, -UNIT),
            "down" => (0, UNIT),
            _ => (0, 0),
        };
        Self {
            x: self.x + x,
            y: self.y + y,
        }
    }

    pub fn direction(self, other: Self) -> &'static str {
        let (dx, dy) = (other.x - self.x, other.y - self.y);
        if dx.abs() >= dy.abs() {
            if dx < 0 { "left" } else { "right" }
        } else if dy < 0 {
            "up"
        } else {
            "down"
        }
    }

    pub fn overlaps(self, other: Self) -> bool {
        (self.x - other.x).abs() < UNIT && (self.y - other.y).abs() < UNIT
    }

    pub fn edge(self, other: Self) -> Option<&'static str> {
        let dx = (self.x - other.x).abs();
        let dy = (self.y - other.y).abs();
        (dx.max(dy) == UNIT && dx.min(dy) < UNIT).then(|| self.direction(other))
    }
}

// 0.6.x stored just the four directions. Materialise those slots without
// touching the old file until the user's next successful settings change.
pub fn aligned(devices: &[Device]) -> Positions {
    let mut map = Positions::from([(LOCAL.into(), Position::default())]);
    for d in devices {
        let side = if SIDES.contains(&d.side.as_str()) {
            d.side.as_str()
        } else {
            "right"
        };
        let point = vacant(&map, side);
        map.insert(d.id.clone(), point);
    }
    map
}

pub fn vacant(map: &Positions, side: &str) -> Position {
    // Continue at the outer edge of the actual neighbour. A partially
    // offset display is not necessarily on a multiple of UNIT.
    let mut base = map[LOCAL];
    let delta = Position::default().step(side);
    if delta == Position::default() {
        return base;
    }
    loop {
        let point = base.step(side);
        let next = map.values().filter(|p| p.overlaps(point)).max_by_key(|p| {
            let dx = i64::from(p.x - base.x);
            let dy = i64::from(p.y - base.y);
            let progress = dx * i64::from(delta.x) + dy * i64::from(delta.y);
            (progress, -(dx.abs() + dy.abs()))
        });
        let Some(&neighbour) = next else {
            return point;
        };
        base = neighbour;
    }
}

pub fn valid(map: &Positions, devices: &[Device]) -> bool {
    map.contains_key(LOCAL)
        && map.len() == devices.len() + 1
        && devices.iter().all(|d| map.contains_key(&d.id))
        && map.values().all(|p| p.valid())
        && map
            .values()
            .enumerate()
            .all(|(i, p)| !map.values().take(i).any(|q| p.overlaps(*q)))
}

// Keep a deliberate offset along an edge. A tiny corner overlap is not a
// snap target. The router can still join free-standing diagonal neighbours.
fn faces(a: Position, b: Position) -> bool {
    a.edge(b).is_some() && (a.x - b.x).abs().min((a.y - b.y).abs()) < UNIT - ALIGN_BAND
}

// A drop near a common edge snaps the perpendicular axis.
// Dropping in the centre of another screen swaps the two positions.
pub fn place(map: &Positions, id: &str, raw: Position) -> Option<Positions> {
    let old = *map.get(id)?;
    if !raw.valid() {
        return None;
    }
    let mut next = map.clone();
    next.remove(id);
    let mut best = None;
    for (key, &p) in &next {
        if (raw.x - p.x).abs() <= 240 && (raw.y - p.y).abs() <= 240 {
            let swap = key.clone();
            next.insert(swap, old);
            next.insert(id.into(), p);
            return Some(next);
        }
        for side in SIDES {
            let mut at = p.step(side);
            let horizontal = at.y == p.y;
            if horizontal && (raw.y - p.y).abs() > UNIT / 8 {
                at.y = raw.y;
            }
            if !horizontal && (raw.x - p.x).abs() > UNIT / 8 {
                at.x = raw.x;
            }
            let distance = if horizontal {
                (at.x - raw.x).abs()
            } else {
                (at.y - raw.y).abs()
            };
            // Help a slightly overlapping drop find a legal landing, without
            // pulling a free card in from the same distance outside the edge.
            let reach = if p.overlaps(raw) {
                ALIGN_BAND
            } else {
                UNIT / 8
            };
            if distance > reach || !faces(p, at) || !at.valid() {
                continue;
            }
            let mut options = vec![at];
            // Align to perpendicular seams at T junctions and inside corners.
            for q in next.values() {
                let mut aligned = at;
                if horizontal {
                    aligned.y = q.y + (at.y - q.y).signum() * UNIT;
                } else {
                    aligned.x = q.x + (at.x - q.x).signum() * UNIT;
                }
                if (aligned.x - raw.x).abs().max((aligned.y - raw.y).abs()) <= UNIT / 8
                    && faces(p, aligned)
                    && faces(*q, aligned)
                {
                    options.push(aligned);
                }
            }
            for candidate in options {
                if !candidate.valid() || next.values().any(|q| q.overlaps(candidate)) {
                    continue;
                }
                // The nearest valid target wins. Adding a neighbour never
                // justifies pulling a card further from the pointer.
                let score = (
                    (candidate.x - raw.x).pow(2) + (candidate.y - raw.y).pow(2),
                    candidate.x,
                    candidate.y,
                );
                if best.is_none_or(|(s, _)| score < s) {
                    best = Some((score, candidate));
                }
            }
        }
    }
    let at = best.map_or(raw, |(_, p)| p);
    if next.values().any(|p| p.overlaps(at)) {
        return None;
    }
    next.insert(id.into(), at);
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_after_an_offset_neighbour_keeps_the_row_connected() {
        for side in SIDES {
            let home = Position::default();
            let mut neighbour = home.step(side);
            if neighbour.x == 0 {
                neighbour.x += 330;
            } else {
                neighbour.y -= 330;
            }
            let map = Positions::from([(LOCAL.into(), home), ("peer".into(), neighbour)]);
            assert_eq!(vacant(&map, side), neighbour.step(side));
            assert_eq!(neighbour.edge(vacant(&map, side)), Some(side));
        }
    }

    #[test]
    fn free_card_does_not_jump_to_a_corner_or_chase_an_extra_seam() {
        let home = Position::default();
        let mut map = Positions::from([(LOCAL.into(), home), ("b".into(), home.step("right"))]);
        for raw in [Position { x: 1170, y: 0 }, Position { x: 1080, y: 910 }] {
            assert_eq!(place(&map, "b", raw).unwrap()["b"], raw);
        }
        map.insert("left".into(), home.step("left"));
        let drop = |x, y| place(&map, "b", Position { x, y }).unwrap()["b"];
        assert_eq!(drop(-68, 1090), home.step("down"));
        assert_eq!(drop(-190, 1030), Position { x: -190, y: 1000 });
        assert_eq!(drop(-440, 1030), Position { x: -440, y: 1000 });
    }

    #[test]
    fn snap_offset_swap_and_free_move_include_local() {
        let home = Position::default();
        let map = Positions::from([(LOCAL.into(), home), ("b".into(), home.step("right"))]);
        let swapped = place(&map, LOCAL, Position { x: 1020, y: 10 }).unwrap();
        assert_eq!(swapped["b"], home);
        assert_eq!(swapped[LOCAL].edge(home), Some("left"));
        assert_eq!(
            place(&map, LOCAL, Position { x: 130, y: -112 }).unwrap(),
            map
        );
        let offset = place(&map, "b", Position { x: 1080, y: 500 }).unwrap();
        assert_eq!(offset["b"], Position { x: 1000, y: 500 });
        assert_eq!(home.edge(offset["b"]), Some("right"));
        let free = place(&map, LOCAL, Position { x: -412, y: -300 }).unwrap();
        assert_eq!(free[LOCAL].edge(free["b"]), None);
        assert!(place(&map, LOCAL, Position { x: 500, y: 500 }).is_none());
        assert!(place(&map, "b", Position { x: i32::MIN, y: 0 }).is_none());
        assert_eq!(vacant(&map, "right"), Position { x: 2000, y: 0 });
        assert!(home.edge(Position { x: 1000, y: 1000 }).is_none());
    }
}
