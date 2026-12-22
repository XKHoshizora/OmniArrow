//! Quartz event services. All active displays use global logical points,
//! including on Retina desktops with different backing scales.
use super::{DISPLAY_INTERVAL, Desktop, Event, Geometry, Shared};
use anyhow::{Result, ensure};
use std::{
    cell::Cell,
    collections::BTreeSet,
    ffi::c_void,
    ptr::null_mut,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub const OS: &str = "macOS";
type Ref = *mut c_void;
type Callback = unsafe extern "C" fn(Ref, u32, Ref, Ref) -> Ref;
#[derive(Default, Clone, Copy)]
#[repr(C)]
struct Point {
    x: f64,
    y: f64,
}
#[repr(C)]
struct Rect {
    origin: Point,
    size: Point,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGGetActiveDisplayList(capacity: u32, displays: *mut u32, count: *mut u32) -> i32;
    fn CGDisplayBounds(id: u32) -> Rect;
    fn CGPreflightListenEventAccess() -> bool;
    fn CGPreflightPostEventAccess() -> bool;
    fn CGEventTapCreate(
        location: u32,
        placement: u32,
        options: u32,
        mask: u64,
        callback: Callback,
        ctx: Ref,
    ) -> Ref;
    fn CGEventTapEnable(tap: Ref, enabled: bool);
    fn CGEventCreate(source: Ref) -> Ref;
    fn CGEventGetLocation(event: Ref) -> Point;
    fn CGEventGetIntegerValueField(event: Ref, field: u32) -> i64;
    fn CGEventSetIntegerValueField(event: Ref, field: u32, value: i64);
    fn CGEventSetFlags(event: Ref, flags: u64);
    fn CGEventSourceKeyState(state: i32, code: u16) -> bool;
    fn CGEventSourceButtonState(state: i32, button: u32) -> bool;
    fn CGEventCreateMouseEvent(source: Ref, kind: u32, location: Point, button: u32) -> Ref;
    fn CGEventCreateKeyboardEvent(source: Ref, key: u16, down: bool) -> Ref;
    fn CGEventCreateScrollWheelEvent2(
        source: Ref,
        unit: u32,
        count: u32,
        y: i32,
        x: i32,
        z: i32,
    ) -> Ref;
    fn CGEventPost(location: u32, event: Ref);
    fn CGWarpMouseCursorPosition(point: Point) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRunLoopGetCurrent() -> Ref;
    static kCFRunLoopDefaultMode: Ref;
    fn CFMachPortCreateRunLoopSource(allocator: Ref, port: Ref, order: isize) -> Ref;
    fn CFRunLoopAddSource(loop_ref: Ref, source: Ref, mode: Ref);
    fn CFRunLoopRemoveSource(loop_ref: Ref, source: Ref, mode: Ref);
    fn CFRunLoopRunInMode(mode: Ref, seconds: f64, return_after_source: u8) -> i32;
    fn CFMachPortInvalidate(port: Ref);
    fn CFRelease(reference: *const c_void);
}

// Physical evdev -> Carbon virtual key. Command maps to Super.
const KEYS: &[(u16, u16)] = &[
    (1, 53),
    (2, 18),
    (3, 19),
    (4, 20),
    (5, 21),
    (6, 23),
    (7, 22),
    (8, 26),
    (9, 28),
    (10, 25),
    (11, 29),
    (12, 27),
    (13, 24),
    (14, 51),
    (15, 48),
    (16, 12),
    (17, 13),
    (18, 14),
    (19, 15),
    (20, 17),
    (21, 16),
    (22, 32),
    (23, 34),
    (24, 31),
    (25, 35),
    (26, 33),
    (27, 30),
    (28, 36),
    (29, 59),
    (30, 0),
    (31, 1),
    (32, 2),
    (33, 3),
    (34, 5),
    (35, 4),
    (36, 38),
    (37, 40),
    (38, 37),
    (39, 41),
    (40, 39),
    (41, 50),
    (42, 56),
    (43, 42),
    (44, 6),
    (45, 7),
    (46, 8),
    (47, 9),
    (48, 11),
    (49, 45),
    (50, 46),
    (51, 43),
    (52, 47),
    (53, 44),
    (54, 60),
    (55, 67),
    (56, 58),
    (57, 49),
    (58, 57),
    (59, 122),
    (60, 120),
    (61, 99),
    (62, 118),
    (63, 96),
    (64, 97),
    (65, 98),
    (66, 100),
    (67, 101),
    (68, 109),
    (69, 71),
    (70, 107),
    (71, 89),
    (72, 91),
    (73, 92),
    (74, 78),
    (75, 86),
    (76, 87),
    (77, 88),
    (78, 69),
    (79, 83),
    (80, 84),
    (81, 85),
    (82, 82),
    (83, 65),
    (86, 10),
    (87, 103),
    (88, 111),
    (96, 76),
    (97, 62),
    (98, 75),
    (99, 105),
    (100, 61),
    (102, 115),
    (103, 126),
    (104, 116),
    (105, 123),
    (106, 124),
    (107, 119),
    (108, 125),
    (109, 121),
    (110, 114),
    (111, 117),
    (119, 113),
    (125, 55),
    (126, 54),
];
fn modifier(k: u16) -> u64 {
    match k {
        42 | 54 => 1 << 17,
        29 | 97 => 1 << 18,
        56 | 100 => 1 << 19,
        125 | 126 => 1 << 20,
        _ => 0,
    }
}

struct Mac {
    origin: (i32, i32),
    map: Geometry,
    pos: Point,
    parked: Option<(Point, Point)>,
    held: [bool; 4],
    modifiers: BTreeSet<u16>,
    click: Option<(Instant, u16, Point, i64)>,
}

fn cursor_position() -> Option<Point> {
    // SAFETY: this snapshot is owned here, read once and released immediately.
    unsafe {
        let event = CGEventCreate(null_mut());
        if event.is_null() {
            return None;
        }
        let p = CGEventGetLocation(event);
        CFRelease(event);
        Some(p)
    }
}

impl Drop for Mac {
    fn drop(&mut self) {
        self.restore_cursor();
    }
}
fn displays() -> Result<((i32, i32), Geometry)> {
    let mut ids = [0; crate::display::MAX_DISPLAYS + 1];
    let mut count = 0;
    // SAFETY: Quartz writes at most the provided capacity. Bounds use
    // the same global logical coordinates as the event tap and warps.
    let result = unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut count) };
    ensure!(
        result == 0 && (count as usize) < ids.len(),
        tr!(display_size)
    );
    let rects = ids[..count as usize]
        .iter()
        .map(|&id| {
            // SAFETY: active display identifiers are borrowed only for this call.
            let r = unsafe { CGDisplayBounds(id) };
            [
                r.origin.x as i32,
                r.origin.y as i32,
                r.size.x as i32,
                r.size.y as i32,
            ]
        })
        .collect();
    Geometry::native(rects)
}

pub fn open() -> Result<Box<dyn Desktop>> {
    let (origin, map) = displays()?;
    Ok(Box::new(Mac {
        origin,
        map,
        pos: Point::default(),
        parked: None,
        held: [false; 4],
        modifiers: BTreeSet::new(),
        click: None,
    }))
}
struct Context {
    router: Shared,
    origin: Cell<(i32, i32)>,
    disabled: AtomicBool,
}

unsafe extern "C" fn callback(_: Ref, kind: u32, event: Ref, ptr: Ref) -> Ref {
    // SAFETY: the run loop retains the callback only during capture. Context
    // outlives the event tap; borrowed CGEvents are never retained.
    let ctx = unsafe { &*(ptr as *const Context) };
    if kind >= 0xffff_fffe {
        ctx.disabled.store(true, Ordering::Release);
        return event;
    }
    if event.is_null() {
        return event;
    }
    let field = |n| unsafe { CGEventGetIntegerValueField(event, n) } as i32;
    let mut r = ctx.router.lock();
    let blocked = match kind {
        5 | 6 | 7 | 27 => {
            if kind != 5 && r.focus.mouse == crate::router::LOCAL {
                // A Quartz drag is positive evidence that a physical
                // button is still down, even after emergency reclaim.
                return event;
            }
            let p = unsafe { CGEventGetLocation(event) };
            let (x, y) = ctx.origin.get();
            r.motion(
                (p.x - f64::from(x)) as i32,
                (p.y - f64::from(y)) as i32,
                field(4),
                field(5),
            )
        }
        1..=4 | 25 | 26 => {
            let b = match kind {
                1 | 2 => 1,
                3 | 4 => 3,
                _ => 2,
            };
            r.input(Event::Button(b, kind % 2 == 1))
        }
        10..=12 => {
            let k = field(9) as u16;
            if let Some(&(code, _)) = KEYS.iter().find(|&&(_, key)| key == k) {
                let down = kind == 10 || kind == 12 && unsafe { CGEventSourceKeyState(1, k) };
                r.input(Event::Key(code, down))
            } else {
                r.focus.keyboard != crate::router::LOCAL
            }
        }
        22 => r.input(Event::Wheel(
            -field(12).clamp(-32, 32),
            field(11).clamp(-32, 32),
        )),
        _ => false,
    };
    if blocked { null_mut() } else { event }
}

impl Desktop for Mac {
    fn restore_cursor(&mut self) {
        if let Some((park, prior)) = self.parked.take()
            && let Some(now) = cursor_position()
            && (now.x - park.x).abs() < 1.
            && (now.y - park.y).abs() < 1.
        {
            // SAFETY: restore only our own parked pointer. Local motion wins.
            unsafe { CGWarpMouseCursorPosition(prior) };
        }
    }
    fn size(&self) -> (i32, i32) {
        self.map.size()
    }
    fn origin(&self) -> (i32, i32) {
        self.origin
    }
    fn refresh(&mut self) -> Result<Geometry> {
        let (origin, map) = displays()?;
        if origin != self.origin || self.map != map {
            self.origin = origin;
            self.map = map.clone();
            let (x, y) = map.nearest((
                (self.pos.x - origin.0 as f64) as i32,
                (self.pos.y - origin.1 as f64) as i32,
            ));
            self.pos = Point {
                x: (x + origin.0).into(),
                y: (y + origin.1).into(),
            };
            self.parked = None;
            self.click = None;
        }
        Ok(map)
    }
    fn park_cursor(&mut self) {
        // Background AppKit agents cannot reliably hide another app's cursor.
        // Place the hotspot on the last row, away from macOS Hot Corners. A
        // warp posts no click or motion and never needs a foreground window.
        if self.parked.is_some() {
            return;
        }
        let Some(prior) = cursor_position() else {
            return;
        };
        let (ox, oy) = self.origin;
        let Some([x, y, w, h]) = self
            .map
            .monitor((prior.x.floor() as i32 - ox, prior.y.floor() as i32 - oy))
        else {
            return;
        };
        if w < 96 {
            return;
        }
        // Keep the inactive cursor near its last horizontal position. A fixed
        // position at the far right flashes across the desktop on short returns.
        let park = Point {
            x: prior
                .x
                .clamp((x + ox + 48).into(), (x + ox + w - 48).into()),
            y: (y + oy + h - 1).into(),
        };
        // SAFETY: read button state from the combined session. Do not move
        // a pointer involved in an existing local drag.
        unsafe {
            if !(0..3).any(|b| CGEventSourceButtonState(0, b))
                && CGWarpMouseCursorPosition(park) == 0
            {
                self.parked = Some((park, prior));
            }
        }
    }
    fn prepare_receiver(&mut self) -> Result<()> {
        // SAFETY: permission preflight never modifies the permission database.
        ensure!(unsafe { CGPreflightPostEventAccess() }, tr!(accessibility));
        Ok(())
    }
    fn capture(&mut self, r: Shared, stop: &AtomicBool, ready: &dyn Fn()) -> Result<()> {
        let context = Context {
            router: r,
            origin: Cell::new(self.origin),
            disabled: AtomicBool::new(false),
        };
        let mask = [1, 2, 3, 4, 5, 6, 7, 10, 11, 12, 22, 25, 26, 27]
            .into_iter()
            .fold(0u64, |n, k| n | (1u64 << k));
        // SAFETY: all CF objects are created, scheduled, unscheduled and released
        // on one thread. Neither the tap nor the context escapes this scope.
        unsafe {
            ensure!(
                CGPreflightListenEventAccess() && CGPreflightPostEventAccess(),
                tr!(input_monitoring)
            );
            let tap = CGEventTapCreate(
                1,
                0,
                0,
                mask,
                callback,
                (&raw const context).cast_mut().cast(),
            );
            ensure!(!tap.is_null(), tr!(mac_events));
            let src = CFMachPortCreateRunLoopSource(null_mut(), tap, 0);
            if src.is_null() {
                CFMachPortInvalidate(tap);
                CFRelease(tap);
                anyhow::bail!(tr!(quartz))
            }
            let run = CFRunLoopGetCurrent();
            CFRunLoopAddSource(run, src, kCFRunLoopDefaultMode);
            CGEventTapEnable(tap, true);
            ready();
            let mut away = false;
            let mut next_display = Instant::now();
            while !stop.load(Ordering::Acquire) && !context.disabled.load(Ordering::Acquire) {
                CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.008, 1);
                if Instant::now() >= next_display {
                    next_display = Instant::now() + DISPLAY_INTERVAL;
                    if let Ok(map) = self.refresh() {
                        context.origin.set(self.origin);
                        context.router.lock().set_local_geometry(map);
                    }
                }
                let (mouse, _, warp) = context.router.lock().poll();
                if let Some((x, y)) = warp {
                    self.parked = None;
                    CGWarpMouseCursorPosition(Point {
                        x: (x + self.origin.0).into(),
                        y: (y + self.origin.1).into(),
                    });
                } else if mouse && !away {
                    self.park_cursor();
                }
                away = mouse;
            }
            CGEventTapEnable(tap, false);
            CFRunLoopRemoveSource(run, src, kCFRunLoopDefaultMode);
            CFMachPortInvalidate(tap);
            CFRelease(src);
            CFRelease(tap);
        }
        ensure!(!context.disabled.load(Ordering::Acquire), tr!(input_paused));
        Ok(())
    }
    fn inject(&mut self, e: Event) -> Result<()> {
        // SAFETY: events are validated in Receiver. Each Quartz create result is
        // null-checked, posted once, and released on the receiver thread.
        unsafe {
            let v = match e {
                Event::Move(x, y) => {
                    let was_parked = self.parked.take().is_some();
                    self.pos = Point {
                        x: (x + self.origin.0).into(),
                        y: (y + self.origin.1).into(),
                    };
                    if was_parked {
                        // Move the hotspot to the seam before posting the first
                        // hover event. Quartz can otherwise expose the parked spot.
                        CGWarpMouseCursorPosition(self.pos);
                    }
                    let (t, b) = if self.held[1] {
                        (6, 0)
                    } else if self.held[3] {
                        (7, 1)
                    } else if self.held[2] {
                        (27, 2)
                    } else {
                        (5, 0)
                    };
                    CGEventCreateMouseEvent(null_mut(), t, self.pos, b)
                }
                Event::Button(k, down) => {
                    self.held[k as usize] = down;
                    let (t, b) = match k {
                        1 => (1, 0),
                        2 => (25, 2),
                        _ => (3, 1),
                    };
                    let m = CGEventCreateMouseEvent(null_mut(), t + u32::from(!down), self.pos, b);
                    if down {
                        let count = match self.click {
                            Some((at, last, p, n))
                                if last == k
                                    && at.elapsed() < Duration::from_millis(400)
                                    && (p.x - self.pos.x).abs() < 5.
                                    && (p.y - self.pos.y).abs() < 5. =>
                            {
                                n + 1
                            }
                            _ => 1,
                        };
                        self.click = Some((Instant::now(), k, self.pos, count));
                    }
                    if !m.is_null() {
                        CGEventSetIntegerValueField(m, 1, self.click.map_or(1, |c| c.3))
                    }
                    m
                }
                Event::Key(k, down) => {
                    let Some(&(_, key)) = KEYS.iter().find(|&&(ev, _)| ev == k) else {
                        return Ok(());
                    };
                    if modifier(k) != 0 {
                        if down {
                            self.modifiers.insert(k);
                        } else {
                            self.modifiers.remove(&k);
                        }
                    }
                    CGEventCreateKeyboardEvent(null_mut(), key, down)
                }
                Event::Wheel(x, y) => CGEventCreateScrollWheelEvent2(null_mut(), 1, 2, y, -x, 0),
                _ => return Ok(()),
            };
            ensure!(!v.is_null(), tr!(quartz_event));
            CGEventSetFlags(
                v,
                self.modifiers
                    .iter()
                    .fold(0, |flags, &k| flags | modifier(k)),
            );
            CGEventPost(0, v);
            CFRelease(v)
        }
        Ok(())
    }
}
