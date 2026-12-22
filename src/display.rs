//! One canvas device can own several physical displays. All routing pixels
//! are relative to the virtual desktop's top left. Only native adapters know
//! its signed OS origin. Build edge segments once per topology change.
use anyhow::{Result, ensure};
use serde::{Deserialize, Deserializer, Serialize};

pub type Point = (i32, i32);
pub type Rect = [i32; 4]; // x, y, width, height in the input API's units
pub const MAX_DISPLAYS: usize = 16;
const INSET: i32 = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Geometry {
    rects: Vec<Rect>,
    size: Point,
    // Opposite sides form pairs: left/right, top/bottom.
    edges: [Edge; 4],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    segments: Vec<(i32, i32)>,
    pub length: i32,
}

impl Edge {
    fn new(mut segments: Vec<(i32, i32)>) -> Self {
        segments.sort_unstable();
        let mut merged: Vec<(i32, i32)> = Vec::new();
        for (start, end) in segments {
            if let Some(last) = merged.last_mut()
                && last.1 >= start
            {
                last.1 = last.1.max(end);
            } else {
                merged.push((start, end));
            }
        }
        let length = merged.iter().map(|(a, b)| b - a).sum();
        Self {
            segments: merged,
            length,
        }
    }

    // Holes have no rank. A shared seam inside one desktop is never a
    // route to another machine, even if the monitors have different DPIs.
    pub fn rank(&self, pixel: i32) -> Option<i32> {
        let mut offset = 0;
        for &(a, b) in &self.segments {
            if pixel < a {
                return None;
            }
            if pixel < b {
                return Some(offset + pixel - a);
            }
            offset += b - a;
        }
        None
    }

    fn pixel(&self, mut rank: i32) -> i32 {
        rank = rank.max(0);
        for &(a, b) in &self.segments {
            if rank < b - a {
                return a + rank;
            }
            rank -= b - a;
        }
        self.segments.last().map_or(0, |&(_, b)| b - 1)
    }
}

impl Geometry {
    pub fn single(width: i32, height: i32) -> Self {
        // Also used for synthetic devices and the offline size placeholder.
        Self::build(vec![[0, 0, width, height]], (width, height))
    }

    /// Normalise only at the OS boundary. Mirrors represent one input area.
    pub fn native(mut rects: Vec<Rect>) -> Result<(Point, Self)> {
        ensure!(
            !rects.is_empty() && rects.len() <= MAX_DISPLAYS,
            "invalid monitor count"
        );
        let left = rects.iter().map(|r| r[0]).min().unwrap();
        let top = rects.iter().map(|r| r[1]).min().unwrap();
        let (mut width, mut height) = (0, 0);
        for [x, y, w, h] in &mut rects {
            ensure!(
                (64..=32768).contains(w)
                    && (64..=32768).contains(h)
                    && x.checked_add(*w).is_some()
                    && y.checked_add(*h).is_some()
                    && x.abs_diff(left) <= (32768 - *w) as u32
                    && y.abs_diff(top) <= (32768 - *h) as u32,
                "invalid monitor bounds"
            );
            *x -= left;
            *y -= top;
            width = width.max(*x + *w);
            height = height.max(*y + *h);
        }
        rects.sort_unstable();
        rects.dedup();
        Ok(((left, top), Self::build(rects, (width, height))))
    }

    fn build(rects: Vec<Rect>, size: Point) -> Self {
        let mut sides: [Vec<_>; 4] = Default::default();
        for &[x, y, w, h] in &rects {
            if x == 0 {
                sides[0].push((y, y + h));
            }
            if x + w == size.0 {
                sides[1].push((y, y + h));
            }
            if y == 0 {
                sides[2].push((x, x + w));
            }
            if y + h == size.1 {
                sides[3].push((x, x + w));
            }
        }
        Self {
            rects,
            size,
            edges: sides.map(Edge::new),
        }
    }

    pub fn size(&self) -> Point {
        self.size
    }
    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.rects.len()
    }
    pub fn side(&self, index: usize) -> &Edge {
        &self.edges[index]
    }

    pub fn entry(&self, side: usize, rank: i32) -> Point {
        let pixel = self.edges[side].pixel(rank);
        match side {
            0 => (INSET, pixel),
            1 => (self.size.0 - 1 - INSET, pixel),
            2 => (pixel, INSET),
            _ => (pixel, self.size.1 - 1 - INSET),
        }
    }

    pub fn monitor(&self, (x, y): Point) -> Option<Rect> {
        self.rects
            .iter()
            .copied()
            .find(|&[a, b, w, h]| (a..a + w).contains(&x) && (b..b + h).contains(&y))
    }

    pub fn visible(&self, p: Point) -> bool {
        self.monitor(p).is_some()
    }

    /// The absolute cursor and every injected movement must land on glass.
    pub fn nearest(&self, (x, y): Point) -> Point {
        let x = x.clamp(0, self.size.0 - 1);
        let y = y.clamp(0, self.size.1 - 1);
        self.rects
            .iter()
            .map(|&[a, b, w, h]| (x.clamp(a, a + w - 1), y.clamp(b, b + h - 1)))
            .min_by_key(|&(a, b)| (x - a).pow(2) + (y - b).pow(2))
            .unwrap()
    }

    /// Park relative motion inside one monitor, never against a seam or
    /// the edge of an offset display that intersects the desktop midpoint.
    pub fn anchor(&self) -> Rect {
        *self.rects.iter().max_by_key(|r| r[2] * r[3]).unwrap()
    }

    pub fn center(&self) -> Point {
        let [x, y, w, h] = self.anchor();
        (x + w / 2, y + h / 2)
    }
}

// The LAN and the optional local input helper see neither the original
// signed origin nor display names, serial numbers or OS scale factors.
impl Serialize for Geometry {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.rects.serialize(serializer)
    }
}
impl<'de> Deserialize<'de> for Geometry {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        let rects = Vec::<Rect>::deserialize(de)?;
        let (origin, geometry) = Self::native(rects).map_err(serde::de::Error::custom)?;
        if origin != (0, 0) {
            return Err(serde::de::Error::custom("non-local display origin"));
        }
        Ok(geometry)
    }
}
