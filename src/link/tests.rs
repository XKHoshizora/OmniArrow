use super::*;
use std::net::TcpListener;

pub(super) fn sockets() -> (Arc<TcpStream>, Arc<TcpStream>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let server = listener.accept().unwrap().0;
    (Arc::new(server), Arc::new(client))
}

fn connect(host: &Identity, client: &Identity) -> (Session, Session) {
    let (a, b) = sockets();
    thread::scope(|s| {
        let server = s.spawn(move || Session::hello(a, host, true));
        let client = Session::hello(b, client, false).unwrap();
        (server.join().unwrap().unwrap(), client)
    })
}

#[test]
fn a_refusal_consumes_exactly_one_introduction_and_sends_no_display_details() {
    let (host, receiver) = connect(&identity().unwrap(), &identity().unwrap());
    receiver.send(&(Device::default(), true)).unwrap();
    receiver.send(&"next frame").unwrap();
    host.decline().unwrap();
    assert!(
        receiver
            .read::<Option<(Introduction, bool)>>()
            .unwrap()
            .is_none()
    );
    assert_eq!(host.read::<String>().unwrap(), "next frame");
}

#[test]
fn pre_sync_peer_still_exchanges_input_without_layout_frames() {
    let display = Device {
        name: "Desk".into(),
        os: "Windows".into(),
        w: 1440,
        h: 900,
        ..Device::default()
    };
    for current_is_host in [true, false] {
        let (a, b) = connect(&identity().unwrap(), &identity().unwrap());
        let (mut current, legacy) = if current_is_host { (a, b) } else { (b, a) };
        // The previous peer sends its actual device fields without a board
        // capability and ignores fields it does not understand.
        legacy.send(&(&display, true)).unwrap();
        assert!(current.introduce(&display, true, false, false).unwrap());
        assert!(!current.sync_board);
        assert!(!current.wait_for_host);
        let router = Shared::new(Mutex::new(crate::router::Router::new(display.clone())));
        assert_eq!(
            current.bind_displays(&router).unwrap(),
            Geometry::single(1440, 900)
        );
        assert!(!current.maps_displays());
        let (seen, known): (Device, bool) = legacy.read().unwrap();
        assert!(known && seen.valid());
        assert_eq!(seen.name, display.name);
        let (host, receiver) = if current_is_host {
            (current, legacy)
        } else {
            (legacy, current)
        };
        host.send(&Event::Move(30, 40)).unwrap();
        assert_eq!(receiver.read::<Event>().unwrap(), Event::Move(30, 40));
    }
}

#[test]
fn display_updates_are_directional_and_require_current_negotiation() {
    let (mut host, mut client) = connect(&identity().unwrap(), &identity().unwrap());
    let q = Outbox::default();
    let changed =
        serde_json::to_vec(&DisplayChange::Changed(1, Geometry::single(1280, 800))).unwrap();
    let mapped = serde_json::to_vec(&DisplayChange::Mapped(1)).unwrap();
    q.changed_display(Geometry::single(1280, 800));
    assert!(client.apply_display(&q, &mapped).is_err());
    assert!(host.apply_display(&q, &changed).is_err());
    let local = Device {
        w: 1280,
        h: 800,
        ..Default::default()
    };
    let router = Shared::new(Mutex::new(crate::router::Router::new(local)));
    host.mapping = Some(router.clone());
    client.mapping = Some(router);
    assert!(host.apply_display(&q, &mapped).is_err());
    assert!(client.apply_display(&q, &changed).is_err());
    assert!(host.apply_display(&q, br#"{"Changed":[1,[]]}"#).is_err());
    assert!(q.mapping_pending());
    client.apply_display(&q, &mapped).unwrap();
    assert!(!q.mapping_pending());
    assert!(client.apply_display(&q, &mapped).is_err());
}

#[test]
fn a_pause_requires_a_capable_host_and_a_receiver() {
    for (host, capable) in [(true, true), (false, false), (false, true)] {
        let (a, b) = connect(&identity().unwrap(), &identity().unwrap());
        let (mut reader, writer) = if host { (a, b) } else { (b, a) };
        reader.wait_for_host = capable;
        writer.send_raw(&[HOST_PAUSED]).unwrap();
        let result = reader.run(&Outbox::default(), None, None, |_| {
            panic!("unexpected input")
        });
        if !host && capable {
            assert_eq!(result.unwrap(), SessionEnd::HostPaused);
        } else {
            assert_eq!(result.unwrap_err().to_string(), "unexpected host pause");
        }
    }
}

#[test]
fn only_a_negotiated_host_can_change_the_receiver_view() {
    for (to_host, sync, x) in [
        (true, true, 1000),
        (false, false, 1000),
        (false, true, i32::MAX),
    ] {
        let (a, b) = connect(&identity().unwrap(), &identity().unwrap());
        let (mut receiver, source) = if to_host { (a, b) } else { (b, a) };
        receiver.sync_board = sync;
        let mut packet = vec![BOARD];
        serde_json::to_writer(
            &mut packet,
            &serde_json::json!({
                "offset": {"x":x, "y":0}, "mouse":"here", "keyboard":"here",
                "mode":"click", "split":false
            }),
        )
        .unwrap();
        source.send_raw(&packet).unwrap();
        let view = Mutex::new(None);
        let err = receiver
            .run(&Outbox::default(), None, Some(&view), |_| {
                panic!("unexpected input")
            })
            .unwrap_err();
        assert!(view.lock().is_none());
        assert_eq!(
            err.to_string(),
            if to_host || !sync {
                "unexpected layout"
            } else {
                "invalid layout offset"
            }
        );
    }
}

#[test]
fn lan3_keeps_legacy_identity_and_uses_fresh_pairing_transcripts() {
    let old = || {
        snow::Builder::new("Noise_XX_25519_ChaChaPoly_BLAKE2s".parse().unwrap())
            .generate_keypair()
            .unwrap()
    };
    let (host, client) = (old(), old());
    let h = Identity::upgrade(host.private.as_slice().try_into().unwrap()).unwrap();
    let c_key = Identity::upgrade(client.private.as_slice().try_into().unwrap()).unwrap();
    let session = || connect(&h, &c_key);
    let (a, b) = session();
    let negotiated = a.channel.negotiated().unwrap();
    assert_eq!(negotiated.0, "X25519MLKEM768");
    assert_eq!(b.channel.negotiated().unwrap(), negotiated);
    assert_eq!(
        a.peer.id,
        hex::encode(Sha256::digest(client.public.as_slice()))
    );
    assert_eq!(
        b.peer.id,
        hex::encode(Sha256::digest(host.public.as_slice()))
    );
    assert!(a.code == b.code);
    a.send(&"host").unwrap();
    assert_eq!(b.read::<String>().unwrap(), "host");
    b.send(&"receiver").unwrap();
    assert_eq!(a.read::<String>().unwrap(), "receiver");
    let (c, d) = session();
    assert!(c.code == d.code && a.code != c.code);
    assert_eq!(a.peer.id, c.peer.id);
    assert_eq!(b.peer.id, d.peer.id);
    assert_eq!(a.signature_pin, c.signature_pin);
    assert_eq!(b.signature_pin, d.signature_pin);
    assert_ne!(a.signature_pin, b.signature_pin);
}

#[test]
fn lan3_rejects_a_lan1_initiator_before_pairing() {
    let (host, old_client) = sockets();
    let old_key = identity().unwrap();
    let mut lan1 = snow::Builder::new("Noise_XX_25519_ChaChaPoly_BLAKE2s".parse().unwrap())
        .prologue(b"OmniArrow/LAN/1")
        .unwrap()
        .local_private_key(&old_key.key)
        .unwrap()
        .build_initiator()
        .unwrap();
    let mut old_hello = [0; MAX];
    let n = lan1.write_message(&[], &mut old_hello).unwrap();
    frame(&old_client, &old_hello[..n]).unwrap();
    assert!(Session::hello(host, &identity().unwrap(), true).is_err());
}

#[test]
fn lan3_rejects_previous_hybrid_protocol() {
    let (host, old_client) = sockets();
    let old_key = identity().unwrap();
    let protocol = b"OmniArrow/LAN/2/TLS13/X25519MLKEM768";
    let mut lan2 = snow::Builder::new(PATTERN.parse().unwrap())
        .prologue(protocol)
        .unwrap()
        .local_private_key(&old_key.key)
        .unwrap()
        .build_initiator()
        .unwrap();
    let mut first = [0u8; MAX];
    let n = lan2.write_message(protocol, &mut first).unwrap();
    frame(&old_client, &first[..n]).unwrap();
    assert!(Session::hello(host, &identity().unwrap(), true).is_err());
}

#[test]
fn lan3_never_retries_an_older_handshake() {
    let (old_host, client) = sockets();
    thread::scope(|threads| {
        let result = threads.spawn(move || Session::hello(client, &identity().unwrap(), false));
        let mut buf = [0; MAX];
        let first = receive(&old_host, &mut buf, IDLE).unwrap();
        assert_eq!(first.len(), 32 + PROTOCOL.len());
        assert!(first.ends_with(PROTOCOL));
        old_host.shutdown(Shutdown::Write).unwrap();
        assert!(result.join().unwrap().is_err());
        assert_eq!((&*old_host).read(&mut buf).unwrap(), 0);
    })
}

#[test]
fn tls_requires_the_matched_key_on_each_side() {
    for wrong_host in [false, true] {
        let (a, b) = sockets();
        let server = tls::ephemeral().unwrap();
        let client = tls::ephemeral().unwrap();
        let other = tls::ephemeral().unwrap();
        let host_pin = if wrong_host { &other } else { &server }.cert[0].to_vec();
        let client_pin = if wrong_host { &client } else { &other }.cert[0].to_vec();
        thread::scope(|s| {
            let h = s.spawn(move || tls::Channel::connect(&a, true, server, client_pin));
            let guest = tls::Channel::connect(&b, false, client, host_pin);
            let host = h.join().unwrap();
            if wrong_host {
                assert!(guest.is_err());
            }
            assert!(host.is_err());
        });
    }
}

#[test]
fn tls_frames_keep_boundaries_and_support_simultaneous_writes() {
    let (a, b) = connect(&identity().unwrap(), &identity().unwrap());
    thread::scope(|scope| {
        for (sender, receiver, tag) in [(&a, &b, 1u8), (&b, &a, 2u8)] {
            scope.spawn(move || {
                for i in 0..96 {
                    let count = [1, MAX, 17, 1924][i % 4];
                    sender.send_raw(&vec![tag; count]).unwrap();
                }
            });
            scope.spawn(move || {
                let mut buf = [0; MAX];
                for i in 0..96 {
                    let n = receiver.read_payload(&mut buf).unwrap();
                    assert_eq!(n, [1, MAX, 17, 1924][i % 4]);
                    assert!(buf[..n].iter().all(|&v| v == tag));
                }
            });
        }
    });
    assert!(a.send_raw(&[]).is_err());
    assert!(b.send_raw(&[0; MAX + 1]).is_err());
}

#[test]
#[ignore = "optional loopback handshake timing, excludes pairing and TCP connect"]
fn handshake_latency() {
    let (h, g) = (identity().unwrap(), identity().unwrap());
    let mut us = Vec::new();
    for _ in 0..100 {
        let (host, guest) = connect(&h, &g);
        assert!(host.code == guest.code);
        us.push(host.handshake.max(guest.handshake).as_micros());
    }
    us.sort_unstable();
    eprintln!(
        "LAN/3 {KEY_EXCHANGE} ML-DSA-65, 100 handshakes, p50 {} us, p95 {} us",
        us[49], us[94]
    );
}

#[test]
fn key_lease_expires_without_any_traffic_and_discards_in_flight_keys_until_ready() {
    let (mut source, mut receiver) = connect(&identity().unwrap(), &identity().unwrap());
    source.key_guard = true;
    receiver.key_guard = true;
    let q = Outbox::default();
    let (tx, rx) = std::sync::mpsc::channel();
    thread::scope(|scope| {
        let job = scope.spawn(|| {
            receiver.run(&q, None, None, |e| {
                tx.send(e)?;
                Ok(())
            })
        });
        let key = Event::Key(30, true);
        source.send(&key).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), key);
        // A total blackout: no pointer activity and no incidental frame to
        // wake a blocked read. Release must precede the socket idle timeout.
        assert_eq!(
            rx.recv_timeout(Duration::from_millis(1150)).unwrap(),
            Event::ReleaseKeys
        );
        let mut response = [0; MAX];
        let n = source.read_payload(&mut response).unwrap();
        assert_eq!(&response[..n], &[7]);
        for event in [
            key,
            Event::Key(30, false),
            Event::Key(31, true),
            Event::Key(31, false),
        ] {
            source.send(&event).unwrap();
        }
        source.send_key_signal(KeySignal::Pulse).unwrap();
        source.send(&Event::Move(6, 7)).unwrap();
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)).unwrap(),
            Event::Move(6, 7)
        );
        source.send_key_signal(KeySignal::Ready).unwrap();
        for e in [key, Event::Key(30, false)] {
            source.send(&e).unwrap();
            assert_eq!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), e);
        }
        source.send_raw(&[GOODBYE]).unwrap();
        assert_eq!(job.join().unwrap().unwrap(), SessionEnd::Disconnect);
        assert!(rx.try_recv().is_err());
    });
}

#[test]
fn guard_controls_require_negotiation_direction_and_a_pending_recovery() {
    let (mut host, mut client) = connect(&identity().unwrap(), &identity().unwrap());
    let q = Outbox::default();
    let mut lease = key_guard::Lease::default();
    for side in [&host, &client] {
        for b in [6, 7, 8] {
            assert!(lease.control(side, &q, b).is_err());
        }
    }
    host.key_guard = true;
    client.key_guard = true;
    assert!(lease.control(&host, &q, 6).is_err());
    assert!(lease.control(&host, &q, 8).is_err());
    assert!(lease.control(&client, &q, 7).is_err());
    assert!(lease.control(&client, &q, 8).is_err());
    assert_eq!(q.pending_input(), 0);
}
