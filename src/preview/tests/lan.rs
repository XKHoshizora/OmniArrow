//! Optional two-process performance fixture. No native desktop, production
//! identities, input hooks, files or real screen data. Both endpoints must
//! be test binaries. The listener accepts one designated private address.
use super::*;
use crate::{link, router::Router};
use std::{
    net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream},
    sync::atomic::AtomicU8,
    thread,
};

fn setup(host: bool) -> link::Session {
    let addr = |name| std::env::var(name).unwrap().parse::<Ipv4Addr>().unwrap();
    let receiver = addr("OA_FIXTURE_RECEIVER");
    let source = addr("OA_FIXTURE_SOURCE");
    assert!(
        (receiver.is_private() && source.is_private())
            || (source.is_loopback() && receiver.is_loopback())
    );
    let stream = if host {
        let port = std::env::var("OA_FIXTURE_PORT")
            .unwrap()
            .parse::<u16>()
            .unwrap();
        assert!(port >= 1024);
        TcpStream::connect_timeout(
            &SocketAddrV4::new(receiver, port).into(),
            Duration::from_secs(5),
        )
        .unwrap()
    } else {
        let listener = TcpListener::bind((receiver, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        eprintln!("OA_FIXTURE_READY {}", listener.local_addr().unwrap().port());
        let start = Instant::now();
        loop {
            assert!(
                start.elapsed() < Duration::from_secs(150),
                "fixture timeout"
            );
            match listener.accept() {
                Ok((sock, remote)) if remote.ip() == source => break sock,
                Ok(_) => continue,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(20))
                }
                Err(e) => panic!("{e}"),
            }
        }
    };
    // A Windows listener passes its nonblocking mode to accepted sockets.
    stream.set_nonblocking(false).unwrap();
    let mut session =
        link::Session::hello(Arc::new(stream), &link::identity().unwrap(), host).unwrap();
    let me = Device {
        preview: true,
        view_invites: true,
        name: if host { "Fixture A" } else { "Fixture B" }.into(),
        os: if host { "Windows" } else { "macOS" }.into(),
        w: if host { 3440 } else { 1440 },
        h: if host { 1440 } else { 900 },
        ..Default::default()
    };
    assert!(!session.introduce(&me, false, false).unwrap());
    assert_eq!(
        session.peer.name,
        if host { "Fixture B" } else { "Fixture A" }
    );
    assert!(session.peer.view_invites);
    session
        .confirm(&AtomicU8::new(link::YES), &AtomicBool::new(false))
        .unwrap();
    session
}

fn send_entry(r: &mut Router) {
    assert!(r.motion(3439, 720, 100, 0));
    assert!(r.motion(0, 0, -40, 0));
    assert!(r.poll().2.is_some());
}

#[test]
#[ignore = "two disposable test endpoints only, see docs/verification-0.4.2.zh-CN.md"]
fn two_computer_latency() {
    let host = match std::env::var("OA_FIXTURE_ROLE").as_deref() {
        Ok("source") => true,
        Ok("receiver") => false,
        _ => panic!("select a test role"),
    };
    let session = setup(host);
    let out = Arc::new(Outbox::default());
    let mut device = session.peer.clone();
    device.side = "right".into();
    let peer = Hub::default().connect(&device, &out, true).unwrap();
    let mut r = Router::new(Device {
        w: 3440,
        h: 1440,
        ..Default::default()
    });
    r.connect(device, out.clone());
    let (tx, rx) = std::sync::mpsc::channel();
    let io = out.clone();
    let net = peer.clone();
    let reader = thread::spawn(move || {
        let mut echo = r;
        let _ = session.run(&io, Some(&net), None, |e| {
            if let Event::Move(x, y) = e {
                assert_eq!((x, y), (6, if host { 720 } else { 450 }));
                if !host {
                    send_entry(&mut echo);
                }
                tx.send(()).unwrap();
            }
            Ok(())
        });
    });
    let start = Instant::now();
    let mut count = 0;
    let mut local = Router::new(Device {
        w: 3440,
        h: 1440,
        ..Default::default()
    });
    let mut d = peer.device.clone();
    d.side = "right".into();
    local.connect(d, out.clone());
    let wait = Duration::from_secs(4);
    if host {
        for mode in [Mode::Static, Mode::Wallpaper, Mode::Live, Mode::Static] {
            if mode != Mode::Static {
                let before = peer.state.lock().rx;
                assert!(peer.request(mode, true));
                crate::app::tests::wait_for(|| {
                    peer.visible(true);
                    tick(&peer);
                    let s = peer.state.lock();
                    s.rx > before && s.selected == mode && s.grant == mode && s.sent.is_some()
                });
            } else if let Some(invite) = peer.info().exchange.invite() {
                peer.end_view(invite);
            }
            let mut us = Vec::new();
            for _ in 0..100 {
                peer.visible(true);
                tick(&peer);
                let sent = Instant::now();
                send_entry(&mut local);
                rx.recv_timeout(wait).unwrap();
                us.push(sent.elapsed().as_micros());
                count += 1;
                thread::sleep(Duration::from_millis(45));
            }
            us.sort_unstable();
            let s = peer.state.lock();
            eprintln!(
                "OA_RTT {mode:?} count=100 p50_us={} p95_us={} max_us={} tx={} rx={}",
                us[49], us[94], us[99], s.tx, s.rx
            );
        }
        assert_eq!(local.crossings, 800);
        assert_eq!(peer.info().grant, Mode::Static);
    } else {
        while count < 400 {
            assert!(start.elapsed() < Duration::from_secs(100));
            if let Exchange::Incoming(v) = peer.info().exchange {
                assert!(v.mutual);
                assert!(peer.respond(v, true));
            }
            peer.visible(true);
            tick(&peer);
            match rx.recv_timeout(Duration::from_millis(4)) {
                Ok(()) => count += 1,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => panic!("fixture disconnected early"),
            }
        }
        let _ = rx.recv_timeout(wait);
    }
    out.close();
    reader.join().unwrap();
    let s = peer.state.lock();
    assert!(s.tx >= 4 && s.rx >= 4);
    eprintln!("OA_FIXTURE_DONE entries={count} tx={} rx={}", s.tx, s.rx);
}
