//! A single centreline for the proposed drop, connected state and handoff.
//! All distances are in painted points. Zoom never changes the logical
//! crossing range.
use super::*;

const STEPS: usize = 24;
const BREATH_SECONDS: f64 = 2.8;

// Split and rejoin at the same point. The two crests always have opposite
// velocities, so an available route never suggests a particular sender.
fn expansion(now: f64) -> f32 {
    let phase = (now / BREATH_SECONDS).fract();
    (0.5 - 0.5 * (std::f64::consts::TAU * phase).cos()) as f32
}

pub(in crate::desktop::board) struct Cable {
    points: [Pos2; STEPS + 1],
    arc: [f32; STEPS + 1],
}

impl Cable {
    pub(in crate::desktop::board) fn new(a: Pos2, b: Pos2, horizontal: bool) -> Self {
        let d = b - a;
        let primary = if horizontal {
            vec2(d.x, 0.)
        } else {
            vec2(0., d.y)
        };
        // Straight for aligned ports. Otherwise leave each edge along its
        // normal and blend in the offset without overshooting either port.
        let arm = primary * 0.46;
        let mut points = [a; STEPS + 1];
        let mut arc = [0.; STEPS + 1];
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let u = 1. - t;
            points[i] = a + d * (t * t * (3. - 2. * t)) + arm * (3. * t * u * (u - t));
            arc[i] = arc[i - 1] + points[i].distance(points[i - 1]);
        }
        Self { points, arc }
    }

    fn at(&self, pos: f32) -> Pos2 {
        let i = self.arc.partition_point(|&d| d < pos).clamp(1, STEPS);
        let t =
            ((pos - self.arc[i - 1]) / (self.arc[i] - self.arc[i - 1]).max(0.001)).clamp(0., 1.);
        self.points[i - 1].lerp(self.points[i], t)
    }

    fn section(&self, start: f32, end: f32) -> Vec<Pos2> {
        let i = self.arc.partition_point(|&d| d <= start);
        let j = self.arc.partition_point(|&d| d < end);
        let mut line = Vec::with_capacity(j.saturating_sub(i) + 2);
        line.push(self.at(start));
        if j > i {
            line.extend_from_slice(&self.points[i..j]);
        }
        line.push(self.at(end));
        line
    }

    /// Monotonic in both axes. Restrict repetitions to the clipped portion,
    /// even when the link is hundreds of thousands of points long.
    fn visible(&self, clip: Rect) -> Option<(f32, f32)> {
        // Beyond 2^24 points the arc table cannot resolve adjacent points.
        if !(0.0..=16_777_216.).contains(&self.arc[STEPS]) {
            return None;
        }
        let mut lo = f32::INFINITY;
        let mut hi = 0_f32;
        for i in 1..=STEPS {
            if let Some((from, to)) = clipped(self.points[i - 1], self.points[i], clip) {
                let arc = self.arc[i - 1]..=self.arc[i];
                lo = lo.min(lerp(arc.clone(), from));
                hi = hi.max(lerp(arc, to));
            }
        }
        (hi > lo && hi - lo <= MAX_VISIBLE_LENGTH).then_some((lo, hi))
    }

    fn stroke(&self, c: &Painter, start: f32, end: f32, width: f32, color: Color32) {
        if end - start > 0.5 {
            c.add(Shape::line(
                self.section(start, end),
                Stroke::new(width, color),
            ));
        }
    }

    // A tapered highlight follows arc length, including around a bend. The
    // outer vertices feather the edge instead of drawing overlapping dots.
    fn crest(
        &self,
        c: &Painter,
        center: f32,
        half: f32,
        limits: std::ops::Range<f32>,
        stroke: Stroke,
    ) {
        let start = (center - half).max(limits.start);
        let end = (center + half).min(limits.end);
        if end - start < 1. {
            return;
        }
        let mut mesh = Mesh::default();
        for i in 0..=12 {
            let s = lerp(start..=end, i as f32 / 12.);
            let intensity = (1. - ((s - center) / half).powi(2)).max(0.).powi(2);
            let at = self.at(s);
            let normal = (self.at(s + 0.5) - self.at(s - 0.5)).normalized().rot90();
            let width = 0.55 + intensity * (0.5 * stroke.width - 0.55);
            let ink = stroke.color.gamma_multiply(intensity);
            for (r, col) in [
                (-width - 0.95, Color32::TRANSPARENT),
                (-width, ink),
                (width, ink),
                (width + 0.95, Color32::TRANSPARENT),
            ] {
                mesh.colored_vertex(at + normal * r, col);
            }
            if i > 0 {
                for k in 0..3 {
                    let base = (i - 1) * 4 + k;
                    mesh.add_triangle(base, base + 1, base + 4);
                    mesh.add_triangle(base + 4, base + 1, base + 5);
                }
            }
        }
        c.add(Shape::mesh(mesh));
    }

    pub(in crate::desktop::board) fn inactive(&self, c: &Painter, p: Palette) {
        if let Some((lo, hi)) = self.visible(c.clip_rect().expand(6.)) {
            let end = hi.min(self.arc[STEPS] - 4.);
            if end > lo.max(4.) {
                dashes(
                    c,
                    &self.section(lo.max(4.), end),
                    tint(p.grid, p.muted, 0.36),
                );
            }
        }
    }

    pub(super) fn paint(
        &self,
        links: &Links<'_>,
        focus: bool,
        motion: Option<f64>,
        handoff: Option<(f32, bool)>,
        pattern: Pattern,
    ) {
        let preview = matches!(pattern, Pattern::Preview);
        let c = links.canvas;
        let p = links.palette;
        let Some((lo, hi)) = self.visible(c.clip_rect().expand(12.)) else {
            return;
        };
        let length = self.arc[STEPS];
        let pad = if preview { 0. } else { (length * 0.15).min(6.) };
        let end = length - pad;
        let span = end - pad;
        if span < 1. {
            return;
        }
        let accent = if preview || focus {
            p.blue
        } else {
            tint(p.blue, p.muted, 0.18)
        };
        let track = tint(
            p.bg,
            accent,
            if preview {
                0.56
            } else if focus {
                0.48
            } else {
                0.41
            },
        );
        if preview {
            self.stroke(c, 0., length, 7., tint(p.bg, p.blue, 0.105));
        }
        self.stroke(c, pad, end, if preview { 2.3 } else { 1.7 }, track);

        if let Some((t, forward)) = handoff {
            let pos = pad + span * t;
            let head = self.at(pos);
            let trail = span.min(54.);
            for (k, strength) in [(1., 0.24), (0.62, 0.53), (0.28, 1.)] {
                let tail = if forward {
                    (pos - k * trail).max(pad)
                } else {
                    (pos + k * trail).min(end)
                };
                self.stroke(
                    c,
                    pos.min(tail),
                    pos.max(tail),
                    2.8,
                    tint(track, p.blue, strength),
                );
            }
            c.circle_filled(head, 5., p.bg);
            c.circle_filled(head, 3.7, p.blue);
            c.ctx().request_repaint_after(Duration::from_millis(16));
            return;
        }

        if let Pattern::Traffic(arrows, opacity) = pattern {
            if !arrows.is_empty() {
                let pitch = span / (span / 94.).ceil();
                let first = ((lo - pad) / pitch).floor().max(0.) as usize;
                let last = ((hi - pad) / pitch).ceil().min((span / pitch).round()) as usize;
                let phase = motion.map_or(0.5, |t| (t / 0.82).fract() as f32);
                for i in first..last {
                    for arrow in arrows.iter() {
                        let t = if arrow.forward { phase } else { 1. - phase };
                        let pos = pad + (i as f32 + t) * pitch;
                        let tangent = (self.at(pos + 0.5) - self.at(pos - 0.5)).normalized();
                        let alpha =
                            ((pos - pad).min(end - pos) / (span * 0.22).min(7.)).clamp(0., 1.);
                        let center = self.at(pos) + tangent.rot90() * arrow.lane;
                        arrow.paint(links, center, tangent, alpha * opacity);
                    }
                }
                if motion.is_some() {
                    c.ctx().request_repaint_after(Duration::from_millis(32));
                }
            }
            return;
        }
        if let (Pattern::Idle, Some(now)) = (pattern, motion) {
            // Measure in arc length so both sides meet at the same time
            // even on a bend. Bound the work to visible pairs at high zoom.
            let open = expansion(now);
            let count = (span / 168.).round().max(1.);
            let pitch = span / count;
            let offset = pitch * (0.055 + 0.285 * open);
            let half = pitch * (0.12 + 0.075 * open);
            let stroke = Stroke::new(3.1 + 1.9 * open, accent.gamma_multiply(0.56 + 0.44 * open));
            let first = ((lo - pad) / pitch).floor().max(0.) as usize;
            let last = ((hi - pad) / pitch).ceil().min(count) as usize;
            for i in first..last {
                let mid = pad + (i as f32 + 0.5) * pitch;
                for center in [mid - offset, mid + offset] {
                    self.crest(c, center, half, pad..end, stroke);
                }
            }
        } else {
            // Anchor the drag preview to distance, so a new crest enters
            // at the port without shifting all the other crests.
            let (pitch, phase, stroke) = if preview {
                let phase = motion.map_or(0.5, |t| (t * 0.8).fract() as f32);
                let ink = if p.dark { hex(0x73ddff) } else { hex(0x006bf2) };
                (span.min(70.), phase, Stroke::new(4.1_f32, ink))
            } else {
                (span / (span / 80.).ceil(), 0.5, Stroke::new(3_f32, accent))
            };
            let first = ((lo - pad) / pitch).floor() as i32 - 1;
            let last = ((hi - pad) / pitch).ceil() as i32 + 1;
            for i in first..last {
                let center = pad + (i as f32 + phase) * pitch;
                let half = pitch * if preview { 0.34 } else { 0.29 };
                self.crest(c, center, half, pad..end, stroke);
            }
        }
        if preview {
            let radius = (length * 0.36).min(5.4);
            for at in [self.points[0], self.points[STEPS]] {
                c.circle_filled(at, radius, p.surface);
                c.circle_filled(at, radius * 0.78, p.blue);
                c.circle_filled(at, radius * 0.37, p.surface);
            }
        }
        if motion.is_some() {
            // egui subtracts one predicted frame from this delay. Coalesced
            // across all visible links, independent of the 300 ms status poll.
            c.ctx().request_repaint_after(Duration::from_millis(32));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decorations_require_a_bounded_visible_interval() {
        let screen = rect(0., 0., 7680., 4320.);
        for offset in [f32::NAN, f32::INFINITY, f32::MAX, 1e9] {
            let cable = Cable::new(Pos2::ZERO, pos2(offset, 10.), true);
            assert!(cable.visible(screen).is_none());
        }
        let wide = Cable::new(pos2(-500_000., 20.), pos2(500_000., 20.), true);
        let (lo, hi) = wide.visible(screen).unwrap();
        assert!((hi - lo - screen.width()).abs() < 1.);
        for bad in [Rect::NOTHING, Rect::EVERYTHING, rect(0., 0., 1e9, 1e9)] {
            assert!(wide.visible(bad).is_none());
        }
    }

    #[test]
    fn cables_meet_both_ports_without_reversing_or_overshooting() {
        for b in [
            pos2(0., 80.),
            pos2(620., 48.),
            pos2(-110., 157.),
            pos2(-480., -182.),
        ] {
            let a = pos2(5., 0.);
            for horizontal in [false, true] {
                let path = Cable::new(a, b, horizontal);
                let reverse = Cable::new(b, a, horizontal);
                let length = path.arc[STEPS];
                assert_eq!(path.at(0.), a);
                assert!(path.at(length).distance(b) < 0.001);
                let mut prev = a;
                for step in 0..=100 {
                    let t = step as f32 / 100.;
                    let p = path.at(length * t);
                    assert!(Rect::from_two_pos(a, b).expand(0.01).contains(p));
                    assert!((p - prev).dot(b - a) >= -0.001);
                    assert!(p.distance(reverse.at(reverse.arc[STEPS] * (1. - t))) < 0.01);
                    prev = p;
                }
            }
        }
    }

    #[test]
    fn breathing_links_open_symmetrically_and_still_links_do_not_move() {
        let ctx = Context::default();
        let render = |start, end, time, preview| {
            let out = ctx.run(RawInput::default(), |ctx| {
                let canvas = ctx.debug_painter().with_clip_rect(rect(0., 0., 680., 160.));
                let links = Links {
                    canvas: &canvas,
                    palette: Palette::new(false),
                    animate: true,
                };
                Cable::new(pos2(start, 20.), pos2(end, 120.), true).paint(
                    &links,
                    true,
                    time,
                    None,
                    if preview {
                        Pattern::Preview
                    } else {
                        Pattern::Idle
                    },
                );
            });
            out.shapes
                .into_iter()
                .filter_map(|v| match v.shape {
                    Shape::Mesh(m) => Some(m.vertices.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let short = render(0., 60., None, false);
        let long = render(0., 640., None, false);
        assert!(long.len() > short.len() && long.len() >= 8);
        assert_eq!(long, render(0., 640., None, false));
        // Sample a bend at rest, at full expansion and after the wrap.
        for end in [60., 640.] {
            let closed = render(0., end, Some(0.), false);
            let open = render(0., end, Some(BREATH_SECONDS / 2.), false);
            assert_eq!(closed, render(0., end, Some(BREATH_SECONDS), false));
            assert_eq!(closed.len(), if end == 60. { 2 } else { 8 });
            assert_eq!(closed.len(), open.len());
            for (i, (a, b)) in closed.iter().zip(&open).enumerate() {
                let peak = |m: &[epaint::Vertex]| {
                    let v = m.iter().max_by_key(|v| v.color.a()).unwrap();
                    (v.pos, v.color.a())
                };
                let (at, dim) = peak(a);
                let (to, bright) = peak(b);
                assert!(dim > 120 && bright > dim + 80);
                assert!(at.distance(to) > 20.);
                assert_eq!(at.x > to.x, i % 2 == 0);
            }
        }
        let fixed = render(0., 640., None, true);
        assert_eq!(fixed, render(0., 640., None, true));
        assert_ne!(
            render(0., 640., Some(0.), true),
            render(0., 640., Some(0.33), true)
        );
        assert!(render(700., 1e6, Some(1.), true).is_empty());
        let clipped = render(-1e6, 1e6, Some(1.), true);
        assert!((8..=14).contains(&clipped.len()));
        assert!(clipped.iter().flatten().all(|v| v.pos.is_finite()));
        let clipped = render(-1e6, 1e6, Some(1.), false);
        assert!((6..=12).contains(&clipped.len()));
        assert!(clipped.iter().flatten().all(|v| v.pos.is_finite()));
    }

    #[test]
    fn breathing_eases_at_both_turns_and_across_long_uptimes() {
        for start in [0., 86400.] {
            let mut previous = expansion(start);
            for step in 1..=336 {
                let time = start + step as f64 / 60.;
                let current = expansion(time);
                assert!((current - previous).abs() < 0.019);
                assert!((current - expansion(time + BREATH_SECONDS)).abs() < 1e-6);
                previous = current;
            }
        }
        for turn in [BREATH_SECONDS / 2., BREATH_SECONDS] {
            assert!((expansion(turn) - expansion(turn - 1. / 60.)).abs() < 0.0004);
            assert_eq!(expansion(turn + 1. / 60.), expansion(turn - 1. / 60.));
        }
    }
}
