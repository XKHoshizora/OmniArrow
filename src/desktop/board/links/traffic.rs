//! A screen crossing and a network connection need not have the same
//! endpoints. Never animate a transfer between two receivers.
use super::*;

#[derive(Debug, PartialEq)]
pub(super) struct Arrow {
    pub forward: bool,
    pub lane: f32,
    picture: bool,
}

impl Arrow {
    pub fn paint(&self, links: &Links<'_>, center: Pos2, tangent: Vec2, alpha: f32) {
        let color = if self.picture {
            links.palette.green
        } else {
            links.palette.blue
        };
        let direction = if self.forward { tangent } else { -tangent };
        let wing = direction.rot90() * 2.9;
        let chevron = |tip: Pos2| {
            let base = tip - direction * 3.;
            links.canvas.add(Shape::line(
                vec![base + wing, tip, base - wing],
                Stroke::new(1.8_f32, color.gamma_multiply(alpha)),
            ));
        };
        if self.picture {
            chevron(center + direction * 3.8);
            chevron(center - direction * 0.8);
        } else {
            chevron(center + direction * 1.5);
        }
    }
}

#[derive(Default)]
pub(super) struct Arrows([Option<Arrow>; 3]);

impl Arrows {
    pub fn between(s: &Snapshot, a: &str, b: &str) -> Self {
        let (id, outbound) = match (a == LOCAL, b == LOCAL) {
            (true, false) => (b, true),
            (false, true) => (a, false),
            _ => return Self::default(),
        };
        let Some(t) = s.traffic.get(id) else {
            return Self::default();
        };
        let picture = |forward: bool| Arrow {
            forward,
            lane: if forward { -10. } else { 10. },
            picture: true,
        };
        Self([
            t.input.then_some(Arrow {
                forward: outbound == (s.role == "host"),
                lane: 0.,
                picture: false,
            }),
            t.sent.then(|| picture(outbound)),
            t.received.then(|| picture(!outbound)),
        ])
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arrow> {
        self.0.iter().flatten()
    }

    pub fn is_empty(&self) -> bool {
        self.iter().next().is_none()
    }
}

impl Links<'_> {
    /// No active direct route (chain or paused input). Show direction
    /// relative to the remote tile, without inventing a crossing.
    pub(in crate::desktop::board) fn at_peer(&self, s: &Snapshot, id: &str, screen: Rect) {
        let arrows = Arrows::between(s, LOCAL, id);
        let count = arrows.iter().count();
        if count == 0 {
            return;
        }
        let center = screen.center_top() - vec2(0., 10.);
        let badge = Rect::from_center_size(center, vec2(11. * count as f32 + 6., 15.));
        self.canvas.rect_filled(badge, 7., self.palette.surface);
        for (i, arrow) in arrows.iter().enumerate() {
            let x = badge.left() + 8.5 + i as f32 * 11.;
            arrow.paint(self, pos2(x, center.y), Vec2::Y, 1.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_depends_on_sender_not_position_or_focus() {
        let dir = tempfile::tempdir().unwrap();
        let mut s = crate::app::tests::window_fixture(dir.path()).snapshot();
        s.role = "host";
        s.traffic.insert(
            "mac".into(),
            crate::activity::Traffic {
                input: true,
                sent: true,
                received: true,
            },
        );
        let directions = |s: &Snapshot, a, b| {
            Arrows::between(s, a, b)
                .iter()
                .map(|arrow| arrow.forward)
                .collect::<Vec<_>>()
        };
        assert_eq!(directions(&s, LOCAL, "mac"), [true, true, false]);
        assert_eq!(directions(&s, "mac", LOCAL), [false, false, true]);
        assert!(directions(&s, "mac", "linux").is_empty());
        assert!(directions(&s, LOCAL, "linux").is_empty());
        s.role = "receiver";
        assert_eq!(directions(&s, "mac", LOCAL), [true, false, true]);
    }
}
