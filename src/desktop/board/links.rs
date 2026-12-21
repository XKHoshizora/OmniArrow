//! Place neighbours from the display edges. The board can grow independently
//! of the size of an individual display, especially on an ultrawide desktop.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Slot {
    pub side: &'static str,
    pub screen: Rect,
    pub add: Pos2,
}

pub(super) struct Layout {
    pub local: Rect,
    pub slots: [Slot; 4],
    pub radius: f32,
}

pub(super) fn layout(area: Rect) -> Layout {
    let width = (area.width() * 0.36).min(area.height() * 0.62).min(296.);
    let size = vec2(width, width * 0.595);
    // Centre the display including the space occupied by its stand.
    let mid = area.center() - vec2(0., 8.);
    let local = Rect::from_center_size(mid, size);
    let radius = if area.height() < 400. { 21. } else { 24. };
    let dx = (area.width() - size.x) * 0.5;
    let gap = (dx * 0.20).clamp(28., 64.);
    let side_w = (dx - gap - 8.).clamp(100., 220.);
    let side_size = vec2(side_w, (side_w * 0.61).clamp(76., 136.));
    let x = size.x * 0.5 + gap + side_w * 0.5;
    let add_x = size.x * 0.5 + radius + (dx * 0.29).clamp(36., 80.);

    // Reserve a full stand between rows. Miniature displays have no stand.
    let dy = (area.height() - size.y) * 0.5 - 8.;
    let vgap = (dy * 0.18).clamp(18., 56.);
    let room = dy - vgap - 8.;
    let h = if room >= 103. {
        (room - 15.).min(124.)
    } else {
        room.clamp(56., 87.)
    };
    let vertical = vec2((h * 1.76).clamp(133., 220.), h);
    let v = size.y * 0.5 + vgap + h * 0.5;
    let add_y = size.y * 0.5 + radius + (dy * 0.48).clamp(28., 68.);
    let slot = |side, offset, extent, add| Slot {
        side,
        screen: Rect::from_center_size(mid + offset, extent),
        add: mid + add,
    };
    Layout {
        local,
        radius,
        slots: [
            slot("left", vec2(-x, 0.), side_size, vec2(-add_x, 0.)),
            slot("right", vec2(x, 0.), side_size, vec2(add_x, 0.)),
            slot(
                "up",
                vec2(0., -v - if h >= 88. { 15. } else { 0. }),
                vertical,
                vec2(0., -add_y),
            ),
            slot("down", vec2(0., v + 15.), vertical, vec2(0., add_y + 15.)),
        ],
    }
}

pub(super) fn receiver(area: Rect, offset: Option<crate::layout::Position>) -> [Rect; 2] {
    // Preserve the host's axes and its partial edge alignment. A peer at the
    // far end of a chain gets a compact view of those two machines only.
    let delta = offset.map_or(vec2(1., 0.), |p| vec2(p.x as f32, p.y as f32));
    let unit = delta / delta.x.abs().max(delta.y.abs()).max(1.);
    let gap = vec2(
        (area.width() * 0.09).clamp(32., 64.),
        (area.height() * 0.12).clamp(36., 64.),
    );
    let w = ((area.width() - gap.x * unit.x.abs() - 16.) / (1. + unit.x.abs()))
        .min((area.height() - gap.y * unit.y.abs() - 32.) * 1.6 / (1. + unit.y.abs()))
        .clamp(1., 296.);
    let size = vec2(w, w * 0.625);
    let mid = area.center() - vec2(0., 8.);
    [-1., 1.].map(|sign| Rect::from_center_size(mid + unit * (size + gap) * (sign * 0.5), size))
}

fn foot(r: Rect, os: &str) -> f32 {
    if r.height() < 88. {
        0.
    } else if os == "macOS" {
        4.
    } else {
        15.
    }
}

pub(super) fn edge(r: Rect, side: &str, os: &str) -> Pos2 {
    match side {
        "left" => r.left_center(),
        "right" => r.right_center(),
        "up" => r.center_top(),
        _ => r.center_bottom() + vec2(0., foot(r, os)),
    }
}

pub(super) fn inward(r: Rect, side: &str, os: &str) -> Pos2 {
    match side {
        "left" => r.right_center(),
        "right" => r.left_center(),
        "up" => r.center_bottom() + vec2(0., foot(r, os)),
        _ => r.center_top(),
    }
}

pub(super) fn dashed(c: &Painter, a: Pos2, b: Pos2, p: Palette) {
    let delta = b - a;
    if delta.length() < 12. {
        return;
    }
    // Clip before tessellation. At 250% a disconnected screen can sit
    // hundreds of thousands of points off-camera.
    let clip = c.clip_rect().expand(5.);
    let (mut lo, mut hi) = (0_f32, 1_f32);
    for (x, step, range) in [
        (a.x, delta.x, clip.x_range()),
        (a.y, delta.y, clip.y_range()),
    ] {
        if step.abs() < f32::EPSILON {
            if !range.contains(x) {
                return;
            }
        } else {
            let u = (range.min - x) / step;
            let v = (range.max - x) / step;
            lo = lo.max(u.min(v));
            hi = hi.min(u.max(v));
        }
    }
    if (hi - lo) * delta.length() < 12. {
        return;
    }
    let (a, b) = (a + delta * lo, a + delta * hi);
    let margin = delta.normalized() * 4.;
    c.extend(Shape::dashed_line(
        &[a + margin, b - margin],
        Stroke::new(1.4_f32, tint(p.grid, p.muted, 0.28)),
        4.,
        5.,
    ));
}

#[derive(Clone, Copy, Default)]
struct Flow {
    // Mouse and keyboard ownership at both ends of this particular seam.
    last: Option<(u8, u8)>,
    pulse: Option<(f64, bool)>,
}

impl Flow {
    fn step(&mut self, now: f64, inputs: Option<(u8, u8)>, motion: bool) -> Option<f32> {
        if !motion || inputs.is_none() {
            self.pulse = None;
        } else if let (Some(old), Some(new)) = (self.last, inputs)
            && old != new
        {
            self.pulse = if old.0 & new.1 != 0 {
                Some((now, true))
            } else if old.1 & new.0 != 0 {
                Some((now, false))
            } else {
                None
            };
        }
        self.last = inputs;
        let (start, outward) = self.pulse?;
        let t = ((now - start) / 0.43).clamp(0., 1.) as f32;
        if t >= 1. {
            self.pulse = None;
            return None;
        }
        let t = t * t * (3. - 2. * t);
        Some(if outward { t } else { 1. - t })
    }
}

/// The board already samples live state every 300 ms. The three lights share
/// those redraws. Only an actual change of input target gets a short fast pass.
pub(super) struct Links<'a> {
    pub canvas: &'a Painter,
    pub palette: Palette,
    pub animate: bool,
}

impl Links<'_> {
    #[cfg(test)]
    pub fn draw(&self, a: Pos2, b: Pos2, peer: &Device, s: &Snapshot) {
        self.between(a, b, &s.local, peer, s)
    }

    pub fn between(&self, a: Pos2, b: Pos2, source: &Device, peer: &Device, s: &Snapshot) {
        let c = self.canvas;
        let p = self.palette;
        let ctx = c.ctx();
        let (now, visible) = ctx.input(|i| (i.time, i.viewport().minimized != Some(true)));
        let motion = self.animate && visible && ctx.style().animation_time > 0.;
        let online = s.ready
            && ((peer.online && (source.id == LOCAL || source.online)) || s.role == "receiver");
        let inputs_on = |id: &str| {
            if s.role == "receiver" && s.receiver_offset.is_none() {
                return 0;
            }
            u8::from(s.focus.mouse == id) | (u8::from(s.focus.keyboard == id) << 1)
        };
        let inputs = inputs_on(&peer.id);
        let id = Id::new(("board-link", s.role, &source.id, &peer.id));
        let phase = ctx.data_mut(|d| {
            d.get_temp_mut_or_default::<Flow>(id).step(
                now,
                online.then_some((inputs_on(&source.id), inputs)),
                motion,
            )
        });
        if !online {
            dashed(c, a, b, p);
            return;
        }
        let length = a.distance(b);
        if length < 12. {
            return;
        }
        let axis = (b - a) / length;
        let inset = axis * (length * 0.15).min(6.);
        let start = a + inset;
        let end = b - inset;
        let accent = if inputs != 0 {
            p.blue
        } else {
            tint(p.blue, p.muted, 0.20)
        };
        let track = tint(p.bg, accent, if inputs != 0 { 0.65 } else { 0.44 });
        c.line_segment([start, end], Stroke::new(1.6_f32, track));
        let center = start + (end - start) * 0.5;
        let spread = (length * 0.165).min(9.);
        let dot = |at: Pos2, size: f32, strength: f32| {
            c.circle_filled(at, size + 1.0, p.bg);
            c.circle_filled(at, size, tint(track, accent, strength));
        };
        if let Some(t) = phase {
            let step = (end - start) * t;
            if step.length_sq() > 0.01 {
                c.line_segment([start, start + step], Stroke::new(2.0_f32, accent));
            }
            dot(start + step, 3.6, 1.);
            ctx.request_repaint_after(Duration::from_millis(32));
        } else {
            // Short vertical gaps only have room for the middle light.
            let count = i32::from(length >= 30.);
            for index in -count..=count {
                let k = index as f32;
                let wave = if motion {
                    ((now as f32 * 2.4 - k * 1.22).cos() + 1.) / 2.
                } else {
                    0.65
                };
                dot(
                    center + axis * (k * spread),
                    1.8 + wave * 1.05,
                    0.35 + wave * 0.65,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn displays_and_empty_targets_stay_inside_from_minimum_to_ultrawide() {
        for w in [508., 732.5, 1044., 2356., 3940.] {
            for h in [318., 368., 463., 780., 896., 1816.] {
                let area = rect(16., 137., w, h);
                let Layout {
                    local,
                    slots,
                    radius,
                } = layout(area);
                assert!(local.height() >= 100. && area.contains_rect(local));
                for slot in slots {
                    let display = slot.screen;
                    assert!(
                        area.contains_rect(display.expand(7.9)),
                        "{w}x{h} {}",
                        slot.side
                    );
                    assert!(!display.expand(8.).intersects(local));
                    let add = Rect::from_center_size(slot.add, Vec2::splat(2. * (radius + 5.)));
                    assert!(area.contains_rect(add));
                    assert!(!local.expand(12.).intersects(add));
                    for other in slots.iter().filter(|s| s.side != slot.side) {
                        assert!(!display.expand(8.).intersects(other.screen));
                        assert!(!add.intersects(other.screen));
                    }
                    for os in ["Windows", "macOS"] {
                        let a = edge(local, slot.side, os);
                        let b = inward(display, slot.side, os);
                        assert!(a.x == b.x || a.y == b.y);
                        let gap = a.distance(b);
                        assert!(
                            (17.9..=72.1).contains(&gap),
                            "{w}x{h} {} gap {gap}",
                            slot.side
                        );
                        assert!((a.distance(slot.add) - radius) <= 92.1);
                    }
                }
                let [host, own] = receiver(area, None);
                assert!(!host.intersects(own) && host.width() <= 296.);
                for display in [host, own] {
                    assert!(area.contains_rect(display.expand(7.9)));
                    assert!(display.bottom() + 15. <= area.bottom());
                }
                assert!((32.0..=64.1).contains(&(own.left() - host.right())));
                for (x, y) in [
                    (-1000, 240),
                    (1000, -640),
                    (0, -1000),
                    (120, 1000),
                    (-3000, -4000),
                ] {
                    let [host, own] = receiver(area, Some(crate::layout::Position { x, y }));
                    assert!(!host.expand(8.).intersects(own));
                    for display in [host, own] {
                        assert!(area.contains_rect(display.expand(7.9)));
                        assert!(display.bottom() + 15. <= area.bottom());
                    }
                    let shift = own.center() - host.center();
                    assert_eq!(shift.x.total_cmp(&0.), x.cmp(&0));
                    assert_eq!(shift.y.total_cmp(&0.), y.cmp(&0));
                }
            }
        }
    }

    #[test]
    fn the_ultrawide_gap_stops_growing() {
        let area = rect(16., 145., 2356., 896.);
        let Layout { local, slots, .. } = layout(area);
        let gap = slots[1].screen.left() - local.right();
        assert_eq!(gap * 1.25, 80.);
        assert_eq!(local.center().x, area.center().x);
        assert_eq!(slots[0].screen.center().y, local.center().y);
    }

    #[test]
    fn rendered_dot_crosses_the_link_in_both_directions_then_settles() {
        let dir = tempfile::tempdir().unwrap();
        let app = crate::app::tests::window_fixture(dir.path());
        let ctx = Context::default();
        let peer = Device {
            id: "right".into(),
            online: true,
            ..Default::default()
        };
        let mut s = app.snapshot();
        s.role = "host";
        s.ready = true;
        let frame = |time, state: &Snapshot, animate| {
            let out = ctx.run(
                RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ctx| {
                    Links {
                        canvas: &ctx.debug_painter(),
                        palette: Palette::new(false),
                        animate,
                    }
                    .draw(pos2(0., 40.), pos2(64., 40.), &peer, state);
                },
            );
            out.shapes
                .into_iter()
                .filter_map(|v| match v.shape {
                    Shape::Circle(c) => Some((c.center.x, c.radius, c.fill)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let pulse = |t, state: &Snapshot| {
            let dots = frame(t, state, true);
            assert_eq!(dots.len(), 2);
            dots[1].0
        };
        assert_eq!(frame(0., &s, true).len(), 6);
        assert_ne!(frame(0.1, &s, true), frame(0.4, &s, true));
        s.focus.mouse.clone_from(&peer.id);
        assert_eq!(pulse(1., &s), 6.);
        assert!((pulse(1.215, &s) - 32.).abs() < 0.01);
        assert!(pulse(1.42, &s) > 57.);
        assert_eq!(frame(1.5, &s, true).len(), 6);
        s.focus.mouse = LOCAL.into();
        assert_eq!(pulse(2., &s), 58.);
        assert!(pulse(2.42, &s) < 7.);
        assert_eq!(frame(2.5, &s, true).len(), 6);
        // In a row A—B—C the move B → C must never look like B → A
        // on the first link, including when a device sits on several edges.
        s.focus.mouse.clone_from(&peer.id);
        assert_eq!(pulse(2.51, &s), 6.);
        s.focus.mouse = "third-screen".into();
        assert_eq!(frame(2.70, &s, true).len(), 6);
        s.focus.mouse.clone_from(&peer.id);
        assert_eq!(frame(2.75, &s, true).len(), 6);
        s.focus.mouse = LOCAL.into();
        assert_eq!(pulse(2.8, &s), 58.);
        ctx.style_mut(|style| style.animation_time = 0.);
        s.focus.keyboard.clone_from(&peer.id);
        let still = frame(3., &s, true);
        assert_eq!(still.len(), 6);
        assert_eq!(still, frame(3.2, &s, true));
        ctx.style_mut(|style| style.animation_time = 0.14);
        assert_eq!(still, frame(3.4, &s, false));
        s.ready = false;
        assert!(frame(4., &s, true).is_empty());
    }

    #[test]
    fn only_focus_changes_request_a_fast_pulse() {
        let mut f = Flow::default();
        assert_eq!(f.step(1., Some((3, 0)), true), None);
        assert_eq!(f.step(2., Some((2, 1)), true), Some(0.));
        assert!(f.step(2.15, Some((2, 1)), true).unwrap() > 0.);
        // A second device can acquire the keyboard independently of the mouse.
        assert_eq!(f.step(2.2, Some((0, 3)), true), Some(0.));
        assert_eq!(f.step(2.4, Some((1, 2)), true), Some(1.));
        assert!(f.step(2.5, Some((1, 2)), true).unwrap() < 1.);
        assert_eq!(f.step(3., Some((1, 2)), true), None);
        assert_eq!(f.step(4., Some((3, 0)), false), None);
        assert_eq!(f.step(5., Some((3, 0)), true), None);
        assert_eq!(f.step(6., Some((0, 3)), true), Some(0.));
        assert_eq!(f.step(6.1, None, true), None);
        assert_eq!(f.step(7., Some((3, 0)), true), None);
    }
}
