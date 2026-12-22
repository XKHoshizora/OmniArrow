//! X11 only. Passive grabs reserve the shortcuts. XInput2 observes local
//! activity without consuming it. An active grab suppresses remote-bound input.
use super::{DISPLAY_INTERVAL, Desktop, Event, Geometry, Shared};
use anyhow::{Context, Result, ensure};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        Event as XEvent,
        randr::ConnectionExt as _,
        xinput::{self, ConnectionExt as _, XIEventMask},
        xproto::*,
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};

pub const OS: &str = "Linux";
struct X11 {
    conn: RustConnection,
    root: Window,
    w: i32,
    h: i32,
    origin: (i32, i32),
}

pub fn open() -> Result<Box<dyn Desktop>> {
    ensure!(
        std::env::var_os("WAYLAND_DISPLAY").is_none()
            && std::env::var("XDG_SESSION_TYPE").as_deref() != Ok("wayland"),
        tr!(wayland)
    );
    open_display(None)
}

pub(crate) fn open_display(display: Option<&str>) -> Result<Box<dyn Desktop>> {
    let (conn, index) = x11rb::connect(display).context(tr!(no_x11))?;
    let s = &conn.setup().roots[index];
    let mut desktop = X11 {
        root: s.root,
        w: s.width_in_pixels.into(),
        h: s.height_in_pixels.into(),
        origin: (0, 0),
        conn,
    };
    desktop.refresh()?;
    Ok(Box::new(desktop))
}

impl X11 {
    fn sample(&self) -> Result<((i32, i32), Geometry)> {
        let c = &self.conn;
        let root = c.get_geometry(self.root)?.reply()?;
        let mut rects = Vec::new();
        // Logical RandR monitors already account for rotations and scaling.
        // Older X servers expose only active scanout rectangles.
        if let Ok(query) = c.randr_query_version(1, 5)
            && let Ok(version) = query.reply()
        {
            let v = (version.major_version, version.minor_version);
            if v >= (1, 5) {
                for m in c.randr_get_monitors(self.root, true)?.reply()?.monitors {
                    rects.push([
                        i32::from(m.x),
                        i32::from(m.y),
                        i32::from(m.width),
                        i32::from(m.height),
                    ]);
                }
            }
            if rects.is_empty() && v >= (1, 3) {
                let resources = c.randr_get_screen_resources_current(self.root)?.reply()?;
                for crtc in resources.crtcs {
                    let m = c
                        .randr_get_crtc_info(crtc, resources.config_timestamp)?
                        .reply()?;
                    if m.mode != NONE && m.width > 0 && m.height > 0 {
                        rects.push([m.x.into(), m.y.into(), m.width.into(), m.height.into()]);
                    }
                }
            }
        }
        let (w, h) = (i32::from(root.width), i32::from(root.height));
        if rects.is_empty() {
            rects.push([0, 0, w, h]);
        }
        let (origin, map) = Geometry::native(rects)?;
        ensure!(
            origin.0 >= 0
                && origin.1 >= 0
                && origin.0 + map.size().0 <= w.min(32768)
                && origin.1 + map.size().1 <= h.min(32768),
            tr!(display_size)
        );
        Ok((origin, map))
    }
    fn warp(&self, (x, y): (i32, i32)) -> Result<()> {
        let (x, y) = (x + self.origin.0, y + self.origin.1);
        self.conn
            .warp_pointer(NONE, self.root, 0, 0, 0, 0, x as i16, y as i16)?;
        self.conn.flush()?;
        Ok(())
    }
    fn fake(&self, kind: u8, code: u8, x: i32, y: i32) -> Result<()> {
        self.conn
            .xtest_fake_input(kind, code, CURRENT_TIME, self.root, x as i16, y as i16, 0)?
            .check()?;
        Ok(())
    }
}

impl Desktop for X11 {
    fn origin(&self) -> (i32, i32) {
        self.origin
    }
    fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }
    fn refresh(&mut self) -> Result<Geometry> {
        let (origin, map) = self.sample()?;
        self.origin = origin;
        (self.w, self.h) = map.size();
        Ok(map)
    }
    fn prepare_receiver(&mut self) -> Result<()> {
        self.conn
            .xtest_get_version(2, 2)?
            .reply()
            .context(tr!(no_xtest))?;
        Ok(())
    }
    fn inject(&mut self, e: Event) -> Result<()> {
        match e {
            Event::Move(x, y) => {
                self.fake(MOTION_NOTIFY_EVENT, 0, x + self.origin.0, y + self.origin.1)?
            }
            Event::Button(b, down) => self.fake(
                if down {
                    BUTTON_PRESS_EVENT
                } else {
                    BUTTON_RELEASE_EVENT
                },
                b as u8,
                0,
                0,
            )?,
            Event::Key(k, down) => self.fake(
                if down {
                    KEY_PRESS_EVENT
                } else {
                    KEY_RELEASE_EVENT
                },
                k as u8 + 8,
                0,
                0,
            )?,
            Event::Wheel(x, y) => {
                for (i, n) in [y, -y, -x, x].into_iter().enumerate() {
                    for _ in 0..n {
                        self.fake(BUTTON_PRESS_EVENT, 4 + i as u8, 0, 0)?;
                        self.fake(BUTTON_RELEASE_EVENT, 4 + i as u8, 0, 0)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn capture(&mut self, r: Shared, stop: &AtomicBool, ready: &dyn Fn()) -> Result<()> {
        let c = &self.conn;
        let mode = GrabMode::ASYNC;
        c.xinput_xi_query_version(2, 1)?
            .reply()
            .context(tr!(xinput))?;
        c.xinput_xi_select_events(
            self.root,
            &[xinput::EventMask {
                deviceid: 1, // XIAllMasterDevices
                mask: vec![
                    XIEventMask::RAW_KEY_PRESS
                        | XIEventMask::RAW_KEY_RELEASE
                        | XIEventMask::RAW_BUTTON_PRESS,
                ],
            }],
        )?
        .check()?;
        for code in [95u8, 96] {
            c.grab_key(false, self.root, ModMask::ANY, code, mode, mode)?
                .check()
                .context(tr!(busy_shortcut))?;
        }
        let mut mouse = false;
        let mut keyboard = false;
        let first = c.query_pointer(self.root)?.reply()?;
        let mut last = (
            i32::from(first.root_x) - self.origin.0,
            i32::from(first.root_y) - self.origin.1,
        );
        let mut anchor = r.lock().geometry().anchor();
        let mut center = r.lock().geometry().center();
        let mut next_display = Instant::now() + DISPLAY_INTERVAL;
        ready();
        while !stop.load(Ordering::Acquire) {
            thread::sleep(Duration::from_millis(6));
            while let Some(event) = c.poll_for_event()? {
                let e = match event {
                    XEvent::XinputRawKeyPress(v) if !keyboard => {
                        r.lock()
                            .local_key((v.detail as u16).saturating_sub(8), true);
                        continue;
                    }
                    XEvent::XinputRawKeyRelease(v) if !keyboard => {
                        r.lock()
                            .local_key((v.detail as u16).saturating_sub(8), false);
                        continue;
                    }
                    XEvent::XinputRawButtonPress(v) if !mouse && v.detail == 1 => {
                        r.lock().primary_click();
                        continue;
                    }
                    XEvent::KeyPress(v) => Event::Key(u16::from(v.detail).saturating_sub(8), true),
                    XEvent::KeyRelease(v) => {
                        Event::Key(u16::from(v.detail).saturating_sub(8), false)
                    }
                    XEvent::ButtonPress(v) => match v.detail {
                        1..=3 => Event::Button(v.detail.into(), true),
                        4 => Event::Wheel(0, 1),
                        5 => Event::Wheel(0, -1),
                        6 => Event::Wheel(-1, 0),
                        7 => Event::Wheel(1, 0),
                        _ => continue,
                    },
                    XEvent::ButtonRelease(v) if v.detail <= 3 => {
                        Event::Button(v.detail.into(), false)
                    }
                    _ => continue,
                };
                r.lock().input(e);
            }
            if Instant::now() >= next_display {
                next_display = Instant::now() + DISPLAY_INTERVAL;
                if let Ok((origin, map)) = self.sample() {
                    let mut router = r.lock();
                    if origin != self.origin || &map != router.geometry() {
                        self.origin = origin;
                        (self.w, self.h) = map.size();
                        anchor = map.anchor();
                        center = map.center();
                        router.set_local_geometry(map);
                        drop(router);
                        let p = c.query_pointer(self.root)?.reply()?;
                        last = (
                            i32::from(p.root_x) - origin.0,
                            i32::from(p.root_y) - origin.1,
                        );
                    }
                }
            }
            let (m, k, warp) = r.lock().poll();
            if k != keyboard {
                if k {
                    ensure!(
                        c.grab_keyboard(false, self.root, CURRENT_TIME, mode, mode)?
                            .reply()?
                            .status
                            == GrabStatus::SUCCESS,
                        tr!(x11_keyboard)
                    );
                } else {
                    c.ungrab_keyboard(CURRENT_TIME)?;
                    r.lock().ungrab();
                }
                keyboard = k;
            }
            if m != mouse {
                if m {
                    let reply = c
                        .grab_pointer(
                            false,
                            self.root,
                            EventMask::BUTTON_PRESS | EventMask::BUTTON_RELEASE,
                            mode,
                            mode,
                            NONE,
                            NONE,
                            CURRENT_TIME,
                        )?
                        .reply()?;
                    ensure!(reply.status == GrabStatus::SUCCESS, tr!(x11_mouse));
                    last = center;
                    self.warp(center)?;
                } else {
                    c.ungrab_pointer(CURRENT_TIME)?;
                }
                mouse = m;
            }
            if let Some(p) = warp {
                last = p;
                self.warp(p)?
            }
            let p = c.query_pointer(self.root)?.reply()?;
            let (x, y) = (
                i32::from(p.root_x) - self.origin.0,
                i32::from(p.root_y) - self.origin.1,
            );
            if last == (x, y) {
                continue;
            }
            let buttons = KeyButMask::BUTTON1 | KeyButMask::BUTTON2 | KeyButMask::BUTTON3;
            let mods =
                KeyButMask::SHIFT | KeyButMask::CONTROL | KeyButMask::MOD1 | KeyButMask::MOD4;
            let mut router = r.lock();
            if mouse
                || (u16::from(p.mask & buttons) == 0
                    && (router.focus.split || u16::from(p.mask & mods) == 0))
            {
                router.motion(x, y, x - last.0, y - last.1);
            }
            drop(router);
            last = (x, y);
            if mouse
                && ((x - center.0).abs() > anchor[2] / 4 || (y - center.1).abs() > anchor[3] / 4)
            {
                last = center;
                self.warp(center)?;
            }
        }
        if mouse {
            c.ungrab_pointer(CURRENT_TIME)?;
            self.warp(center)?
        }
        if keyboard {
            c.ungrab_keyboard(CURRENT_TIME)?;
        }
        c.flush()?;
        Ok(())
    }
}
