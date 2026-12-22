//! Run the real authenticated protocol with synthetic pointer samples and
//! in-memory receivers only. No desktop, profile or preview is opened.
use super::*;
use crate::{
    link,
    native::{Desktop, Receiver},
};
use anyhow::bail;
use std::{
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
    sync::atomic::{AtomicBool, AtomicU8},
    thread,
};

fn monitor_map(left: bool) -> Geometry {
    let offset = if left { -320 } else { 640 };
    Geometry::native(vec![[0, 0, 1600, 900], [offset, 900, 1280, 800]])
        .unwrap()
        .1
}

fn machine(side: &str) -> Device {
    let host = side == "host";
    Device {
        id: LOCAL.into(),
        name: format!("Fixture {side}"),
        os: match side {
            "left" => "macOS",
            "right" => "Linux",
            _ => "Windows",
        }
        .into(),
        w: 1920,
        h: if host { 1080 } else { 1700 },
        ..Device::default()
    }
}

fn start(
    socket: TcpStream,
    me: &Device,
    host: bool,
    r: &Shared,
) -> Result<(link::Session, Geometry)> {
    socket.set_nonblocking(false)?;
    let mut s = link::Session::hello(Arc::new(socket), &link::identity()?, host)?;
    ensure!(
        !s.introduce(me, false, false, false)?,
        "fixture identity reused"
    );
    s.confirm(&AtomicU8::new(link::YES), &AtomicBool::new(false))?;
    let map = s.bind_displays(r)?;
    ensure!(s.maps_displays(), "missing display negotiation");
    Ok((s, map))
}

struct Sink {
    left: bool,
    moves: usize,
    presses: usize,
    releases: usize,
    keys: usize,
    phase: usize,
}

impl Desktop for Sink {
    fn size(&self) -> Point {
        (1920, 1700)
    }
    fn refresh(&mut self) -> Result<Geometry> {
        Ok(if self.phase == 1 {
            Geometry::single(900, 1600)
        } else {
            monitor_map(self.left)
        })
    }
    fn capture(&mut self, _: Shared, _: &AtomicBool, _: &dyn Fn()) -> Result<()> {
        unreachable!()
    }
    fn inject(&mut self, e: Event) -> Result<()> {
        match e {
            Event::Move(x, y) => {
                let rotated = self.phase == 1;
                let expected_x = if !self.left {
                    6
                } else if rotated {
                    893
                } else {
                    1913
                };
                ensure!(
                    (x, y) == (expected_x, if rotated { 800 } else { 450 }),
                    "incorrect landing"
                );
                self.moves += 1;
            }
            Event::Button(_, true) => {
                self.presses += 1;
                if self.presses == 4 {
                    self.phase = 1;
                }
            }
            Event::Button(_, false) => {
                self.releases += 1;
                ensure!(self.releases <= self.presses, "orphan release");
                if self.releases == 5 {
                    self.phase = 2;
                }
            }
            Event::Key(..) => self.keys += 1,
            _ => bail!("unexpected injection"),
        }
        Ok(())
    }
}

fn receive(socket: TcpStream, side: &str) -> Result<()> {
    let me = machine(side);
    let map = monitor_map(side == "left");
    let r = Arc::new(Mutex::new(Router::new(me.clone())));
    r.lock().set_local_geometry(map.clone());
    let (session, _) = start(socket, &me, false, &r)?;
    let out = Outbox::default();
    let mut sink = Sink {
        left: side == "left",
        moves: 0,
        presses: 0,
        releases: 0,
        keys: 0,
        phase: 0,
    };
    let mut receiver = Receiver::new(&mut sink, &me, map);
    let end = session.run(&out, None, Some(&Mutex::new(None)), |e| {
        receiver.apply_live(e, &r, &out, true)
    })?;
    drop(receiver);
    ensure!(end == SessionEnd::Disconnect, "unexpected session end");
    ensure!(
        (sink.moves, sink.presses, sink.releases, sink.keys) == (5, 5, 5, 6),
        "unexpected fixture totals"
    );
    eprintln!("DISPLAY_OK receiver={side} moves=5 presses=5 releases=5 keys=6 changes=2");
    Ok(())
}

fn host(peers: [SocketAddrV4; 2]) -> Result<()> {
    let me = machine("host");
    let r = Arc::new(Mutex::new(Router::new(me.clone())));
    let mut workers = Vec::new();
    let mut ids = Vec::new();
    for (target, side) in peers.into_iter().zip(["left", "right"]) {
        let socket = TcpStream::connect_timeout(&target.into(), Duration::from_secs(6))?;
        let (mut s, map) = start(socket, &me, true, &r)?;
        ensure!(
            map == monitor_map(side == "left") && s.peer.name == format!("Fixture {side}"),
            "unexpected fixture"
        );
        s.peer.side = side.into();
        ids.push(s.peer.id.clone());
        let q = Arc::new(Outbox::new(true));
        r.lock().connect_display(s.peer.clone(), q.clone(), map);
        workers.push(thread::spawn(move || {
            s.run(&q, None, None, |_| bail!("reverse input"))
        }));
    }
    let wait = |id: &str, size: Point| -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(10);
        while r.lock().size_of(id) != Some(size) {
            ensure!(Instant::now() < deadline, "display update timeout");
            thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    };
    for mode in [Follow::Smart, Follow::Click, Follow::Always] {
        for (idx, id) in ids.iter().enumerate() {
            let mut desk = r.lock();
            desk.follow(mode);
            assert!(desk.motion(
                if idx == 0 { 0 } else { 1919 },
                540,
                if idx == 0 { -4 } else { 4 },
                0
            ));
            assert_eq!(&desk.focus.mouse, id);
            assert!(desk.input(Event::Button(1, true)));
            assert_eq!(&desk.focus.keyboard, id);
            for down in [true, false] {
                assert!(desk.input(Event::Key(30, down)));
            }
            // Explicitly cancel a drag. Drop the old up, including when
            // starting an independent contact on the other receiver.
            desk.home();
            assert!(desk.poll().2.is_some());
        }
    }
    for (idx, id) in ids.iter().enumerate() {
        let enter = |desk: &mut Router| {
            assert!(desk.motion(
                if idx == 0 { 0 } else { 1919 },
                540,
                if idx == 0 { -4 } else { 4 },
                0
            ));
            assert!(desk.input(Event::Button(2, true)));
        };
        enter(&mut r.lock());
        wait(id, (900, 1600))?;
        {
            let mut desk = r.lock();
            assert_eq!(desk.focus.mouse, LOCAL);
            assert!(desk.poll().2.is_some());
            enter(&mut desk);
            assert!(desk.input(Event::Button(2, false)));
            desk.motion(0, 0, if idx == 0 { 40 } else { -40 }, 0);
            assert_eq!(desk.poll().2, Some((if idx == 0 { 6 } else { 1913 }, 540)));
        }
        wait(id, (1920, 1700))?;
    }
    for id in ids {
        r.lock().finish_peer(&id);
    }
    for worker in workers {
        let _ = worker.join().unwrap();
    }
    eprintln!("DISPLAY_OK host peers=2 modes=3 changes=4");
    Ok(())
}

#[test]
fn loopback_drags_and_live_display_changes() {
    thread::scope(|scope| {
        let endpoints = ["left", "right"].map(|side| {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
            let address =
                SocketAddrV4::new(Ipv4Addr::LOCALHOST, listener.local_addr().unwrap().port());
            scope.spawn(move || {
                receive(
                    accept(&listener, Ipv4Addr::LOCALHOST, Duration::from_secs(12)).unwrap(),
                    side,
                )
                .unwrap()
            });
            address
        });
        host(endpoints).unwrap();
    });
}

fn accept(listener: &TcpListener, source: Ipv4Addr, timeout: Duration) -> Result<TcpStream> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((socket, remote)) if remote.ip() == source => return Ok(socket),
            Ok(_) => continue,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(25))
            }
            Err(e) => return Err(e.into()),
        }
    }
    bail!("fixture timeout")
}

#[test]
#[ignore = "three isolated LAN test programs only, no native input"]
fn private_lan_drags_and_live_display_changes() -> Result<()> {
    let var = std::env::var;
    let source: Ipv4Addr = var("OA_FIXTURE_SOURCE")?.parse()?;
    ensure!(source.is_private(), "private LAN required");
    let role = var("OA_DISPLAY_ROLE")?;
    if role == "host" {
        let targets = [
            var("OA_DISPLAY_LEFT")?.parse::<SocketAddrV4>()?,
            var("OA_DISPLAY_RIGHT")?.parse()?,
        ];
        ensure!(
            targets
                .iter()
                .all(|addr| addr.ip().is_private() && addr.port() >= 1024 && addr.port() != 44171)
                && targets[0] != targets[1],
            "fixture endpoints only"
        );
        host(targets)
    } else {
        let local: Ipv4Addr = var("OA_FIXTURE_RECEIVER")?.parse()?;
        ensure!(
            local.is_private() && matches!(role.as_str(), "left" | "right"),
            "fixture receiver only"
        );
        let listener = TcpListener::bind((local, 0))?;
        eprintln!("OA_DISPLAY_READY {}", listener.local_addr()?.port());
        let socket = accept(&listener, source, Duration::from_secs(240))?;
        drop(listener);
        receive(socket, &role)
    }
}
