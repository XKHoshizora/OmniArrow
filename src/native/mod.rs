use crate::{
    display::Geometry,
    router::{Device, Event, Outbox, Shared},
};
use anyhow::{Result, ensure};
use std::{
    collections::BTreeSet,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

// Poll on native pumps and the receiver's ordered stream, never in a hook.
const DISPLAY_INTERVAL: Duration = Duration::from_millis(750);

#[cfg(target_os = "linux")]
mod linux;
#[cfg(all(test, target_os = "linux"))]
pub(crate) use linux::open_display;
#[cfg(target_os = "linux")]
pub use linux::{OS, open};
#[cfg(all(test, windows))]
pub(crate) mod test_desktop;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{OS, open};
#[cfg(windows)]
pub(crate) use windows::{input_component, running_elevated};
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{OS, open};

pub trait Desktop: Send {
    fn size(&self) -> (i32, i32);
    // Local only. Changing the primary display may shift every absolute
    // OS coordinate without changing the normalized monitor rectangles.
    fn origin(&self) -> (i32, i32) {
        (0, 0)
    }
    fn refresh(&mut self) -> Result<Geometry> {
        let (w, h) = self.size();
        Ok(Geometry::single(w, h))
    }
    fn capture(&mut self, r: Shared, stop: &AtomicBool, ready: &dyn Fn()) -> Result<()>;
    fn prepare_receiver(&mut self) -> Result<()> {
        Ok(())
    }
    // Only while this computer is sharing and the pointer belongs elsewhere.
    // Implementations must yield to physical input and restore on teardown.
    fn park_cursor(&mut self) {}
    fn restore_cursor(&mut self) {}
    fn inject(&mut self, e: Event) -> Result<()>;
}

pub struct Receiver<'a> {
    desktop: &'a mut dyn Desktop,
    keys: BTreeSet<u16>,
    buttons: BTreeSet<u16>,
    local: Device,
    wire_size: (i32, i32),
    geometry: Geometry,
    origin: (i32, i32),
    next_check: Instant,
    display_unavailable: bool,
    await_move: bool,
}
impl<'a> Receiver<'a> {
    pub fn new(desktop: &'a mut dyn Desktop, local: &Device, geometry: Geometry) -> Self {
        // The authenticated session starts with the host owning the pointer.
        desktop.park_cursor();
        Self {
            origin: desktop.origin(),
            desktop,
            local: local.clone(),
            wire_size: (local.w, local.h),
            geometry,
            next_check: Instant::now(),
            display_unavailable: false,
            await_move: false,
            keys: BTreeSet::new(),
            buttons: BTreeSet::new(),
        }
    }
    pub fn apply_live(
        &mut self,
        mut e: Event,
        router: &Shared,
        out: &Outbox,
        negotiated: bool,
    ) -> Result<()> {
        if Instant::now() >= self.next_check {
            self.next_check = Instant::now() + DISPLAY_INTERVAL;
            let sample = self.desktop.refresh();
            // The OS may transiently report zero outputs or contradictory
            // bounds during a mode switch. Fence just the pointer until a
            // consistent sample returns, even if the size ends up unchanged.
            if sample.is_err() && !self.display_unavailable {
                self.release(true)?;
                self.await_move = true;
            }
            let recovering = self.display_unavailable;
            self.display_unavailable = sample.is_err();
            if let Ok(geometry) = sample
                && (recovering || geometry != self.geometry || self.origin != self.desktop.origin())
            {
                self.release(true)?;
                self.await_move = true;
                self.origin = self.desktop.origin();
                router.lock().set_local_geometry(geometry.clone());
                (self.local.w, self.local.h) = geometry.size();
                if negotiated {
                    self.wire_size = geometry.size();
                    out.changed_display(geometry.clone());
                }
                self.geometry = geometry;
            }
        }
        if e.pointer_sample() {
            if self.display_unavailable || negotiated && out.mapping_pending() {
                // Coordinates emitted before the host installed our new
                // geometry never reach the new desktop, including clicks.
                return Ok(());
            }
            if let Event::Move(x, y) = e {
                let (width, height) = self.wire_size;
                ensure!(
                    (0..width).contains(&x) && (0..height).contains(&y),
                    "invalid pointer"
                );
                if negotiated {
                    ensure!(self.geometry.visible((x, y)), "pointer outside displays");
                } else {
                    // Older hosts know only the original bounding rectangle.
                    let (w, h) = self.geometry.size();
                    let (x, y) = self
                        .geometry
                        .nearest((x * (w - 1) / (width - 1), y * (h - 1) / (height - 1)));
                    e = Event::Move(x, y);
                }
                self.await_move = false;
            } else if self.await_move {
                return Ok(());
            }
        }
        self.apply(e)
    }
    pub fn apply(&mut self, e: Event) -> Result<()> {
        ensure!(e.valid(&self.local), "invalid event");
        match e {
            Event::Key(k, down) | Event::Button(k, down) => {
                let set = if matches!(e, Event::Key(..)) {
                    &mut self.keys
                } else {
                    &mut self.buttons
                };
                if down {
                    set.insert(k);
                } else if !set.contains(&k) {
                    return Ok(());
                }
                self.desktop.inject(e)?;
                if !down {
                    set.remove(&k);
                }
                Ok(())
            }
            Event::ReleaseKeys => self.release(false),
            Event::ReleaseMouse => {
                self.release(true)?;
                self.desktop.park_cursor();
                Ok(())
            }
            Event::Ping => Ok(()),
            _ => self.desktop.inject(e),
        }
    }
    pub fn release_held(&mut self) -> Result<()> {
        let buttons = self.release(true);
        self.release(false).and(buttons)
    }
    fn release(&mut self, mouse: bool) -> Result<()> {
        let held = if mouse { &self.buttons } else { &self.keys };
        let mut result = Ok(());
        for k in held.clone() {
            let up = if mouse {
                Event::Button(k, false)
            } else {
                Event::Key(k, false)
            };
            if let Err(err) = self.apply(up) {
                result = Err(err)
            }
        }
        result
    }
}
impl Drop for Receiver<'_> {
    fn drop(&mut self) {
        // Disconnecting releases held inputs without parking the local cursor.
        let _ = self.release(true);
        let _ = self.release(false);
        // The same desktop can live across several sessions while waiting
        // for a trusted host. Hand the pointer back before that wait begins.
        self.desktop.restore_cursor();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "read-only display enumeration on a real desktop or private display server"]
    fn native_display_map() -> Result<()> {
        let mut desktop = open()?;
        let map = desktop.refresh()?;
        assert_eq!(map.size(), desktop.size());
        assert!(map.visible(map.center()));
        for n in 0..4 {
            for rank in 0..map.side(n).length {
                assert!(map.visible(map.entry(n, rank)));
            }
        }
        assert_eq!(map, desktop.refresh()?);
        eprintln!(
            "NATIVE_DISPLAY_OK size={:?} monitors={}",
            map.size(),
            map.count()
        );
        Ok(())
    }

    #[derive(Debug, PartialEq)]
    enum Action {
        Input(Event),
        Park,
        Restore,
    }
    #[derive(Default)]
    struct Screen {
        actions: Vec<Action>,
        next_origin: Option<Option<(i32, i32)>>,
        origin: (i32, i32),
    }
    impl Desktop for Screen {
        fn size(&self) -> (i32, i32) {
            (1440, 900)
        }
        fn origin(&self) -> (i32, i32) {
            self.origin
        }
        fn refresh(&mut self) -> Result<Geometry> {
            if let Some(next) = self.next_origin.take() {
                self.origin = next.ok_or_else(|| anyhow::anyhow!("no monitors"))?;
            }
            Ok(Geometry::single(1440, 900))
        }
        fn capture(&mut self, _: Shared, _: &AtomicBool, _: &dyn Fn()) -> Result<()> {
            unreachable!()
        }
        fn park_cursor(&mut self) {
            self.actions.push(Action::Park)
        }
        fn restore_cursor(&mut self) {
            self.actions.push(Action::Restore)
        }
        fn inject(&mut self, event: Event) -> Result<()> {
            self.actions.push(Action::Input(event));
            Ok(())
        }
    }

    #[test]
    fn missing_display_and_changed_origin_renew_only_the_pointer_mapping() {
        use crate::router::Router;
        use Event::*;
        for transition in [None, Some((-720, -900))] {
            let mut screen = Screen {
                next_origin: Some(transition),
                ..Default::default()
            };
            let me = Device {
                w: 1440,
                h: 900,
                ..Default::default()
            };
            let r = Shared::new(parking_lot::Mutex::new(Router::new(me.clone())));
            let q = Outbox::default();
            let mut rx = Receiver::new(&mut screen, &me, Geometry::single(1440, 900));
            rx.apply(Key(20, true)).unwrap();
            rx.apply(Button(1, true)).unwrap();
            rx.apply_live(Move(200, 100), &r, &q, true).unwrap();
            if transition.is_none() {
                assert!(!q.mapping_pending());
                rx.apply_live(Button(2, true), &r, &q, true).unwrap();
                rx.next_check = Instant::now();
                rx.apply_live(Ping, &r, &q, true).unwrap();
            }
            assert!(q.mapping_pending());
            rx.apply_live(Key(20, false), &r, &q, true).unwrap();
            q.mapped_display(1).unwrap();
            rx.apply_live(Button(1, true), &r, &q, true).unwrap();
            rx.apply_live(Move(8, 4), &r, &q, true).unwrap();
            drop(rx);
            assert_eq!(
                screen.actions,
                [
                    Action::Park,
                    Action::Input(Key(20, true)),
                    Action::Input(Button(1, true)),
                    Action::Input(Button(1, false)),
                    Action::Input(Key(20, false)),
                    Action::Input(Move(8, 4)),
                    Action::Restore
                ]
            );
        }
    }

    #[test]
    fn resize_releases_drag_and_fences_old_coordinates_until_latest_ack() {
        use crate::router::{DisplayChange, Packet, Router};
        use Event::*;
        let mut screen = Screen::default();
        let me = Device {
            w: 1920,
            h: 1080,
            ..Default::default()
        };
        let r = Shared::new(parking_lot::Mutex::new(Router::new(me.clone())));
        let q = Outbox::default();
        let mut receiver = Receiver::new(&mut screen, &me, Geometry::single(1920, 1080));
        receiver.apply(Button(1, true)).unwrap();
        receiver.apply_live(Move(1900, 1000), &r, &q, true).unwrap();
        assert!(q.mapping_pending());
        assert!(matches!(
            q.packet(),
            Some(Packet::Display(DisplayChange::Changed(1, _)))
        ));
        q.changed_display(Geometry::single(1440, 900));
        assert!(matches!(
            q.packet(),
            Some(Packet::Display(DisplayChange::Changed(2, _)))
        ));
        assert!(q.mapped_display(3).is_err());
        q.mapped_display(1).unwrap();
        for e in [
            Move(300, 400),
            Button(1, true),
            Wheel(0, 1),
            Key(20, true),
            Key(20, false),
        ] {
            receiver.apply_live(e, &r, &q, true).unwrap();
        }
        assert!(q.mapped_display(1).is_err());
        q.mapped_display(2).unwrap();
        assert!(receiver.apply_live(Move(1900, 1000), &r, &q, true).is_err());
        for e in [
            Button(1, true),
            Move(12, 34),
            Button(2, true),
            Button(2, false),
        ] {
            receiver.apply_live(e, &r, &q, true).unwrap();
        }
        drop(receiver);
        let delivered: Vec<_> = screen
            .actions
            .into_iter()
            .filter_map(|event| match event {
                Action::Input(e) => Some(e),
                _ => None,
            })
            .collect();
        assert_eq!(
            delivered,
            [
                Button(1, true),
                Button(1, false),
                Key(20, true),
                Key(20, false),
                Move(12, 34),
                Button(2, true),
                Button(2, false)
            ]
        );
    }

    #[test]
    fn legacy_host_keeps_original_wire_scale_on_receiver_resize() {
        use crate::router::Router;
        for (w, h) in [(640, 480), (3840, 2160)] {
            let me = Device {
                w,
                h,
                ..Default::default()
            };
            let r = Shared::new(parking_lot::Mutex::new(Router::new(me.clone())));
            let mut screen = Screen::default();
            let q = Outbox::default();
            let mut receiver = Receiver::new(&mut screen, &me, Geometry::single(w, h));
            receiver
                .apply_live(Event::Move(w - 1, h - 1), &r, &q, false)
                .unwrap();
            assert!(!q.mapping_pending());
            drop(receiver);
            assert!(
                screen
                    .actions
                    .contains(&Action::Input(Event::Move(1439, 899)))
            );
        }
    }

    #[test]
    fn pointer_departure_and_disconnect_are_distinct() {
        use Action::*;
        use Event::*;
        let mut screen = Screen::default();
        let local = Device {
            w: 1440,
            h: 900,
            ..Default::default()
        };
        {
            let mut rx = Receiver::new(&mut screen, &local, Geometry::single(local.w, local.h));
            for e in [
                Move(120, 70),
                Button(1, true),
                ReleaseMouse,
                Key(18, true),
                Key(18, false),
                ReleaseKeys,
                Move(280, 100),
                Button(1, true),
                Key(18, true),
            ] {
                rx.apply(e).unwrap();
            }
        }
        assert_eq!(
            screen.actions,
            [
                Park,
                Input(Move(120, 70)),
                Input(Button(1, true)),
                Input(Button(1, false)),
                Park,
                Input(Key(18, true)),
                Input(Key(18, false)),
                Input(Move(280, 100)),
                Input(Button(1, true)),
                Input(Key(18, true)),
                Input(Button(1, false)),
                Input(Key(18, false)),
                Restore,
            ]
        );
    }
}
