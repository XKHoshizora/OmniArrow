//! X11 only. Passive grabs reserve the shortcuts. XInput2 observes local
//! activity without consuming it. An active grab suppresses remote-bound input.
use super::{Desktop, Event, Shared};
use anyhow::{Context, Result, ensure};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        Event as XEvent,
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
}

pub fn open() -> Result<Box<dyn Desktop>> {
    ensure!(
        std::env::var_os("WAYLAND_DISPLAY").is_none()
            && std::env::var("XDG_SESSION_TYPE").as_deref() != Ok("wayland"),
        "当前为 Wayland 会话，请使用 X11 桌面"
    );
    open_display(None)
}

pub(crate) fn open_display(display: Option<&str>) -> Result<Box<dyn Desktop>> {
    let (conn, index) = x11rb::connect(display).context("没有找到 X11 桌面，请在图形会话中启动")?;
    let s = &conn.setup().roots[index];
    Ok(Box::new(X11 {
        root: s.root,
        w: s.width_in_pixels.into(),
        h: s.height_in_pixels.into(),
        conn,
    }))
}

impl X11 {
    fn warp(&self, (x, y): (i32, i32)) -> Result<()> {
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
    fn size(&self) -> (i32, i32) {
        (self.w, self.h)
    }
    fn prepare_receiver(&mut self) -> Result<()> {
        self.conn
            .xtest_get_version(2, 2)?
            .reply()
            .context("X11 服务器不支持 XTEST")?;
        Ok(())
    }
    fn inject(&mut self, e: Event) -> Result<()> {
        match e {
            Event::Move(x, y) => self.fake(MOTION_NOTIFY_EVENT, 0, x, y)?,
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
            .context("主机需要 XInput 2.1")?;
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
                .context("F11 或 F12 已被其他程序占用")?;
        }
        let mut mouse = false;
        let mut keyboard = false;
        let first = c.query_pointer(self.root)?.reply()?;
        let mut last = (i32::from(first.root_x), i32::from(first.root_y));
        let center = (self.w / 2, self.h / 2);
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
            let (m, k, warp) = r.lock().poll();
            if k != keyboard {
                if k {
                    ensure!(
                        c.grab_keyboard(false, self.root, CURRENT_TIME, mode, mode)?
                            .reply()?
                            .status
                            == GrabStatus::SUCCESS,
                        "无法独占 X11 键盘"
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
                    ensure!(reply.status == GrabStatus::SUCCESS, "无法独占 X11 鼠标");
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
            let (x, y) = (i32::from(p.root_x), i32::from(p.root_y));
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
                && (x < self.w / 4 || y < self.h / 4 || x > self.w * 3 / 4 || y > self.h * 3 / 4)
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
