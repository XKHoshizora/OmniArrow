use super::*;
use crate::router::{Event, Packet};
use std::time::Instant;
mod lan;

fn peer() -> (Arc<Peer>, Arc<Outbox>) {
    let d = Device {
        preview: true,
        view_invites: true,
        id: "test".into(),
        ..Default::default()
    };
    let out = Arc::new(Outbox::default());
    (Hub::default().connect(&d, &out, true).unwrap(), out)
}
fn pic(out: &Outbox) -> Vec<u8> {
    let Some(Packet::Picture(data)) = out.packet() else {
        panic!("expected preview")
    };
    data
}
fn test_frame(_: Mode) -> Option<Frame> {
    Some(pack(|_, _| [255, 0, 255]))
}
fn tick(p: &Peer) {
    let worker = p.state.lock().worker;
    p.step(worker, || true, test_frame);
}

#[test]
fn picked_cover_is_scoped_to_one_grant_and_never_uses_screen_capture() {
    let (sender, out) = peer();
    let (viewer, _) = peer();
    let (other, _) = peer();
    viewer.select(Mode::Wallpaper);
    let chosen = Arc::new(pack(|_, _| [0, 255, 0]));
    assert!(!sender.set_cover(0, Some(chosen.clone())));
    sender.receive(&[0, 1, 0, ACK]).unwrap();
    sender.allow(Mode::Wallpaper);
    let (scope, manual) = sender.cover_scope().unwrap();
    assert!(!manual && !sender.set_cover(scope, Some(Arc::new(Frame(vec![0; 3])))));
    assert!(sender.set_cover(scope, Some(chosen.clone())));
    assert!(sender.step(
        scope,
        || true,
        |_| panic!("manual cover touched native capture")
    ));
    for _ in 0..BYTES.div_ceil(CHUNK) {
        viewer.receive(&pic(&out)).unwrap();
    }
    assert_eq!(viewer.visible(true).unwrap().0, chosen.0);
    other.allow(Mode::Wallpaper);
    assert!(!other.cover_scope().unwrap().1);
    assert!(sender.set_cover(scope, None));
    assert!(!sender.cover_scope().unwrap().1);
    assert!(sender.step(
        scope,
        || true,
        |_| {
            assert!(sender.set_cover(scope, Some(chosen.clone())));
            test_frame(Mode::Wallpaper)
        }
    ));
    assert!(sender.state.lock().sent.is_none());
    assert!(sender.step(scope, || false, |_| panic!("captured while locked")));
    assert_eq!(pic(&out)[3], PAUSE);
    sender.allow(Mode::Static);
    sender.allow(Mode::Wallpaper);
    assert_ne!(sender.cover_scope().unwrap().0, scope);
    assert!(!sender.cover_scope().unwrap().1);
    assert!(!sender.set_cover(scope, Some(chosen.clone())));
    assert_eq!(Arc::strong_count(&chosen), 1);
    sender.allow(Mode::Live);
    assert!(sender.cover_scope().is_none());
}

#[test]
fn picker_completion_cannot_outlive_a_view_or_reconnect() {
    let (a, sent) = peer();
    let (b, reply) = peer();
    assert!(a.request(Mode::Wallpaper, true));
    assert!(a.cover_scope().is_none());
    b.receive(&pic(&sent)).unwrap();
    let invitation = b.info().exchange.invite().unwrap();
    assert!(b.respond(invitation, true));
    a.receive(&pic(&reply)).unwrap();
    let (worker, _) = a.cover_scope().unwrap();
    let frame = Arc::new(pack(|_, _| [80, 60, 40]));
    assert!(a.set_cover(worker, Some(frame.clone())));
    a.end_view(invitation);
    assert_eq!(Arc::strong_count(&frame), 1);
    assert!(!a.set_cover(worker, Some(frame.clone())));
    let (worker, _) = b.cover_scope().unwrap();
    Hub::default().disconnect(Some(b.clone()));
    assert!(!b.set_cover(worker, Some(frame)));
}

impl Peer {
    // Drive only the synthetic capture callback from the two-window UI test.
    pub(crate) fn sample_color(&self, color: [u8; 3]) {
        let worker = self.state.lock().worker;
        self.step(worker, || true, |_| Some(pack(|_, _| color)));
    }
}

#[test]
fn placeholder_distinguishes_no_grant_from_missing_wallpaper() {
    let (p, _out) = peer();
    assert_eq!(p.info().placeholder, None);
    p.select(Mode::Wallpaper);
    assert_eq!(p.info().placeholder, Some("待授权"));
    p.receive(&[0, 0, 1, ACK]).unwrap();
    assert_eq!(p.info().placeholder, Some("加载中"));
    p.receive(&[0, 0, 1, UNAVAILABLE]).unwrap();
    assert_eq!(p.info().placeholder, Some("暂无封面"));
    p.receive(&[0, 0, 1, PAUSE]).unwrap();
    assert_eq!(p.info().placeholder, Some("已暂停"));
    p.receive(&[0, 0, 0, ACK]).unwrap();
    assert_eq!(p.info().placeholder, Some("待授权"));
    p.select(Mode::Static);
    assert_eq!(p.info().placeholder, None);
}

#[test]
fn requires_native_peers_and_fresh_consent() {
    let hub = Hub::default();
    let mut d = Device::default();
    let out = Arc::new(Outbox::default());
    assert!(hub.connect(&d, &out, true).is_none());
    d.preview = true;
    assert!(hub.connect(&d, &out, false).is_none());
    let first = hub.connect(&d, &out, true).unwrap();
    first.receive(&[0, 2, 2, 0]).unwrap();
    assert_eq!(first.info().grant, Mode::Static);
    first.allow(Mode::Wallpaper);
    assert!(!first.state.lock().wanted());
    first.receive(&[0, 1, 2, 0]).unwrap();
    assert!(first.state.lock().wanted());
    hub.disconnect(Some(first.clone()));
    first.allow(Mode::Live);
    assert!(!first.state.lock().wanted());
    let second = hub.connect(&d, &out, true).unwrap();
    assert_ne!(first.session, second.session);
    assert_eq!(second.info().selected, Mode::Static);
    assert!(!hub.sharing());
}
#[test]
fn frame_assembly_revocation_pause_and_hidden_viewer() {
    let (viewer, v) = peer();
    let (sender, s) = peer();
    viewer.select(Mode::Live);
    sender.receive(&pic(&v)).unwrap();
    sender.allow(Mode::Live);
    tick(&sender);
    for _ in 0..BYTES.div_ceil(CHUNK) {
        let data = pic(&s);
        assert!(data.len() <= 2032);
        viewer.receive(&data).unwrap()
    }
    let image = viewer.visible(true).unwrap();
    assert_eq!(image.0.len(), BYTES);
    assert!(
        image
            .rgb()
            .as_chunks::<3>()
            .0
            .iter()
            .all(|v| *v == [255, 0, 255])
    );
    sender.state.lock().checked = None;
    let worker = sender.state.lock().worker;
    sender.step(worker, || false, |_| panic!("locked"));
    viewer.receive(&pic(&s)).unwrap();
    assert!(viewer.visible(true).is_none());
    assert!(viewer.info().status.contains("暂停"));
    assert_eq!(viewer.info().problem, Some(tr!(preview_remote_paused)));
    assert_eq!(sender.info().problem, Some(tr!(preview_local_paused)));
    sender.state.lock().checked = None;
    tick(&sender);
    viewer.receive(&pic(&s)).unwrap();
    assert_eq!(viewer.state.lock().assembly.len(), CHUNK);
    assert_eq!(sender.info().problem, None);
    sender.allow(Mode::Static);
    viewer.receive(&pic(&s)).unwrap();
    assert!(viewer.state.lock().assembly.is_empty());
    assert!(viewer.visible(false).is_none());
    sender.receive(&pic(&v)).unwrap();
    assert_eq!(sender.info().requested, Mode::Static);
    assert!(viewer.visible(true).is_none());
    sender.receive(&pic(&v)).unwrap();
    assert_eq!(sender.info().requested, Mode::Live);
    assert!(!sender.state.lock().wanted());
}
#[test]
fn revoke_or_sleep_during_capture_drops_image() {
    let (p, out) = peer();
    p.allow(Mode::Live);
    p.receive(&[0, 2, 0, 0]).unwrap();
    let worker = p.state.lock().worker;
    let unlocked = std::cell::Cell::new(true);
    p.step(
        worker,
        || unlocked.get(),
        |mode| {
            unlocked.set(false);
            test_frame(mode)
        },
    );
    assert_eq!(pic(&out), [0, 0, 2, PAUSE]);
    assert_eq!(p.state.lock().tx, 0);
    p.state.lock().checked = None;
    p.step(
        worker,
        || true,
        |_| {
            p.allow(Mode::Static);
            test_frame(Mode::Live)
        },
    );
    assert_eq!(pic(&out), [0, 0, 0, 0]);
    p.allow(Mode::Live);
    p.state.lock().last_request = uptime().checked_sub(LEASE);
    let worker = p.state.lock().worker;
    p.step(worker, || true, |_| panic!("expired interest"));
    assert!(!p.state.lock().wanted());
}
#[test]
fn rejects_partial_reordered_and_unsolicited_frames() {
    let (p, _out) = peer();
    assert!(p.receive(&[0, 12, 0, 0]).is_err());
    assert!(p.receive(&[0, 1, 0]).is_err());
    p.receive(&[0, 0, 2, 2, 0, 10]).unwrap();
    assert!(p.state.lock().assembly.is_empty());
    p.select(Mode::Live);
    for index in [255, 21, 0, 2] {
        let mut data = vec![0, 2, 2, 2, index];
        data.resize(CHUNK + 5, 0);
        p.receive(&data).unwrap();
    }
    assert!(p.state.lock().assembly.is_empty());
    assert!(p.visible(true).is_none());
}
#[test]
fn wallpaper_reuses_still_without_recapture() {
    let (p, out) = peer();
    p.allow(Mode::Wallpaper);
    p.receive(&[0, 1, 1, 0]).unwrap();
    tick(&p);
    for _ in 0..BYTES.div_ceil(CHUNK) {
        assert_eq!(pic(&out)[3], 1)
    }
    p.state.lock().checked = None;
    let worker = p.state.lock().worker;
    p.step(worker, || true, |_| panic!("unexpected refresh"));
    assert_eq!(pic(&out)[3], UNCHANGED);
}

#[test]
fn missing_still_after_fast_restore_requests_fresh_pixels() {
    let (viewer, request) = peer();
    let (sender, delivery) = peer();
    viewer.select(Mode::Wallpaper);
    sender.receive(&pic(&request)).unwrap();
    sender.allow(Mode::Wallpaper);
    let receive_still = || {
        for _ in 0..BYTES.div_ceil(CHUNK) {
            viewer.receive(&pic(&delivery)).unwrap();
        }
        viewer.visible(true).unwrap()
    };
    tick(&sender);
    let first = receive_still();
    // The writer gets no turn between minimizing and restoring.
    assert!(viewer.visible(false).is_none());
    assert!(viewer.visible(true).is_none());
    sender.receive(&pic(&request)).unwrap();
    sender.state.lock().checked = None;
    tick(&sender);
    let unchanged = pic(&delivery);
    assert_eq!(unchanged[3], UNCHANGED);
    viewer.receive(&unchanged).unwrap();
    viewer.receive(&unchanged).unwrap();
    assert!(viewer.visible(true).is_none());
    for expected in [Mode::Static, Mode::Wallpaper] {
        sender.receive(&pic(&request)).unwrap();
        assert_eq!(sender.info().requested, expected);
    }
    sender.sample_color([0, 255, 0]);
    let second = receive_still();
    assert!(first.0 != second.0);
    assert_eq!(viewer.info().grant, Mode::Static);
    // A real lease expiry must still forget the picture.
    viewer.state.lock().last_frame = uptime().checked_sub(LEASE);
    assert!(viewer.visible(true).is_none());
    viewer.visible(false);
    viewer.receive(&unchanged).unwrap();
    assert_eq!(pic(&request), [0, 0, 0, ACK]);
}

#[test]
fn local_visibility_does_not_restart_or_truncate_outgoing_wallpaper() {
    let (p, out) = peer();
    p.select(Mode::Wallpaper);
    p.allow(Mode::Wallpaper);
    p.receive(&[0, 1, 1, ACK]).unwrap();
    tick(&p);
    assert_eq!(pic(&out)[4], 0);
    p.visible(false);
    for n in 1..BYTES.div_ceil(CHUNK) {
        let packet = pic(&out);
        assert_eq!(packet[..5], [0, 0, 1, 1, n as u8]);
    }
    p.visible(true);
    p.state.lock().checked = None;
    let worker = p.state.lock().worker;
    p.step(worker, || true, |_| panic!("unnecessary recapture"));
    assert_eq!(pic(&out), [0, 1, 1, UNCHANGED]);
    assert_eq!(p.state.lock().tx, 1);
    // A change on the receiving computer still has to stop the payload.
    p.state.lock().sent = None;
    p.state.lock().checked = None;
    tick(&p);
    assert_eq!(pic(&out)[4], 0);
    p.receive(&[0, 0, 1, ACK]).unwrap();
    assert_eq!(pic(&out), [0, 1, 1, ACK]);
}
#[test]
fn encrypted_bidirectional_fixture_input_and_grant_isolation() {
    use crate::activity::{LinkEffect, Traffic};
    use crate::app::tests::{SERIAL, make, pair, router, wait_for};
    let _guard = SERIAL.lock();
    let dir = tempfile::tempdir().unwrap();
    let (host, _) = make(dir.path(), "Host", "Windows", 1920, 1080);
    let (client, keys) = make(dir.path(), "Guest", "macOS", 1920, 1080);
    host.enable_previews();
    client.enable_previews();
    let effect = |app: &Arc<crate::app::App>, value| {
        app.command(crate::app::Command {
            action: "linkEffect".into(),
            link_effect: Some(value),
            ..Default::default()
        })
        .unwrap();
    };
    effect(&host, LinkEffect::Traffic);
    pair(&host, &client, "right");
    assert_eq!(client.snapshot().link_effect, LinkEffect::Breathe);
    effect(&client, LinkEffect::Traffic);
    wait_for(|| host.previews.all().len() == 2 && client.previews.all().len() == 2);
    let a = host
        .previews
        .all()
        .into_iter()
        .find(|p| p.session != 0)
        .unwrap();
    let b = client
        .previews
        .all()
        .into_iter()
        .find(|p| p.session != 0)
        .unwrap();
    a.select(Mode::Live);
    b.select(Mode::Wallpaper);
    wait_for(|| a.info().requested == Mode::Wallpaper && b.info().requested == Mode::Live);
    assert_eq!(a.info().grant, Mode::Static);
    assert_eq!(b.info().grant, Mode::Static);
    a.allow(Mode::Wallpaper);
    b.allow(Mode::Live);
    // Generate the first synthetic frames only *after* the receiver sees
    // the pause, so cached thumbnails can't mask a paused transport.
    let control = |action: &str| {
        host.command(crate::app::Command {
            action: action.into(),
            id: a.device.id.clone(),
            ..Default::default()
        })
        .unwrap();
    };
    control("pauseInput");
    wait_for(|| client.snapshot().receiver_paused);
    assert!(a.visible(true).is_none() && b.visible(true).is_none());
    let start = Instant::now();
    assert!(host.snapshot().traffic.is_empty());
    assert!(client.snapshot().traffic.is_empty());
    tick(&a);
    let host_activity = || {
        host.snapshot()
            .traffic
            .get(&a.device.id)
            .copied()
            .unwrap_or_default()
    };
    let client_activity = || {
        client
            .snapshot()
            .traffic
            .get(&b.device.id)
            .copied()
            .unwrap_or_default()
    };
    wait_for(|| host_activity().sent && client_activity().received);
    assert_eq!(
        host_activity(),
        Traffic {
            sent: true,
            ..Default::default()
        }
    );
    assert_eq!(
        client_activity(),
        Traffic {
            received: true,
            ..Default::default()
        }
    );
    tick(&b);
    wait_for(|| a.visible(true).is_some() && b.visible(true).is_some());
    wait_for(|| host_activity().received && client_activity().sent);
    let both = Traffic {
        input: false,
        sent: true,
        received: true,
    };
    assert_eq!(host_activity(), both);
    assert_eq!(client_activity(), both);
    eprintln!("Two encrypted test thumbnails {:?}", start.elapsed());
    assert!(client.snapshot().receiver_paused);
    assert_eq!(a.info().grant, Mode::Wallpaper);
    assert_eq!(b.info().grant, Mode::Live);
    control("resumeInput");
    wait_for(|| !client.snapshot().receiver_paused);
    let r = router(&host);
    let cmd = crate::app::Command {
        action: "target".into(),
        id: a.device.id.clone(),
        which: "keyboard".into(),
        ..Default::default()
    };
    host.command(cmd).unwrap();
    client.previews.confirming.store(true, Ordering::Release);
    r.lock().input(Event::Key(30, true));
    r.lock().input(Event::Key(30, false));
    b.allow(Mode::Static);
    wait_for(|| a.visible(true).is_none());
    a.allow(Mode::Static);
    wait_for(|| b.visible(true).is_none());
    client.previews.confirming.store(false, Ordering::Release);
    r.lock().input(Event::Key(31, true));
    r.lock().input(Event::Key(31, false));
    wait_for(|| keys.lock().contains(&Event::Key(31, false)));
    assert!(!keys.lock().contains(&Event::Key(30, true)));
    wait_for(|| host_activity().input && client_activity().input);
    effect(&host, LinkEffect::Static);
    assert_eq!(host_activity(), Traffic::default());
    effect(&host, LinkEffect::Traffic);
    assert_eq!(host_activity(), Traffic::default());
    host.stop();
    client.stop();
    assert!(host.snapshot().traffic.is_empty() && client.snapshot().traffic.is_empty());
    assert_eq!(host.previews.all().len(), 1);
    assert!(!host.previews.sharing());
}
#[cfg(not(target_os = "macos"))]
#[test]
fn wallpaper_is_a_bounded_local_still() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.png");
    image::RgbImage::from_pixel(800, 600, image::Rgb([0, 255, 0]))
        .save(&path)
        .unwrap();
    let img = wallpaper(&path).unwrap();
    assert_eq!(img.0.len(), BYTES);
    assert_eq!(&img.rgb()[..3], [0, 255, 0]);
    assert!(wallpaper(dir.path()).is_none());
    assert!(wallpaper(std::path::Path::new("missing.jpg")).is_none());
}

// Exercise the real encrypted loopback path with two in-memory desktops.
// Fire the crossing exactly as a new frame is queued, then check arrival and
// focus return. Timings include OS scheduling and never imply physical latency.
#[test]
#[ignore = "optional encrypted loopback timing comparison"]
fn compare_input_with_bidirectional_thumbnails() {
    use crate::app::tests::{SERIAL, make, pair, router, wait_for};
    let _guard = SERIAL.lock();
    let dir = tempfile::tempdir().unwrap();
    let (host, _) = make(dir.path(), "Host", "Windows", 3440, 1440);
    let (guest, moves) = make(dir.path(), "Guest", "macOS", 1728, 1117);
    host.enable_previews();
    guest.enable_previews();
    pair(&host, &guest, "right");
    wait_for(|| host.previews.all().len() == 2 && guest.previews.all().len() == 2);
    let peer = |app: &crate::app::App| {
        app.previews
            .all()
            .into_iter()
            .find(|p| p.session != 0)
            .unwrap()
    };
    let a = peer(&host);
    let b = peer(&guest);
    let r = router(&host);
    for live in [false, true] {
        if live {
            for p in [&a, &b] {
                p.select(Mode::Live);
                p.allow(Mode::Live);
            }
            wait_for(|| {
                [&a, &b].iter().all(|p| {
                    let s = p.state.lock();
                    s.wanted() && s.offered == Mode::Live
                })
            });
        }
        let mut samples = Vec::new();
        for n in 1..=120 {
            moves.lock().clear();
            if live {
                for p in [&a, &b] {
                    p.visible(true);
                    p.state.lock().checked = None;
                    tick(p);
                }
            }
            let start = Instant::now();
            r.lock().motion(3439, 720, 100, 0);
            loop {
                if moves.lock().iter().any(|m| matches!(m, Event::Move(6, _))) {
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(2));
                std::thread::yield_now()
            }
            samples.push(start.elapsed().as_micros());
            let mut guard = r.lock();
            guard.motion(0, 0, -40, 0);
            assert!(guard.poll().2.is_some());
            drop(guard);
            if live {
                let sent = Instant::now();
                while a.state.lock().rx < n || b.state.lock().rx < n {
                    assert!(sent.elapsed() < Duration::from_secs(2));
                    std::thread::yield_now()
                }
            }
        }
        samples.sort_unstable();
        eprintln!(
            "loopback live={live} n=120 p50_us={} p95_us={} max_us={}",
            samples[59], samples[113], samples[119]
        );
    }
    assert_eq!(r.lock().crossings, 480);
    host.stop();
    guest.stop();
}

#[test]
fn invitations_bind_consent_to_exact_scope_and_stop_both_directions() {
    let (a, ao) = peer();
    let (b, bo) = peer();
    for mode in [Mode::Wallpaper, Mode::Live] {
        for mutual in [true, false] {
            assert!(a.request(mode, mutual));
            let ask = pic(&ao);
            b.receive(&ask).unwrap();
            let v = b.info().exchange.invite().unwrap();
            assert_eq!(b.info().grant, Mode::Static);
            assert!(b.info().exchange.pending());
            a.receive(&[0, mode as u8, mode as u8, ACK]).unwrap();
            tick(&a);
            assert_eq!(
                a.state.lock().tx,
                0,
                "a request alone must never send a frame"
            );
            let mut wrong = ask.clone();
            wrong[4] = 2;
            wrong[6] ^= 1;
            a.receive(&wrong).unwrap();
            assert!(a.info().exchange.pending());
            assert!(b.respond(v, true));
            assert!(!b.respond(v, true));
            let reply = pic(&bo);
            a.receive(&reply).unwrap();
            assert_eq!(a.info().selected, mode);
            assert_eq!(a.info().grant, if mutual { mode } else { Mode::Static });
            assert_eq!(b.info().selected, if mutual { mode } else { Mode::Static });
            assert_eq!(b.info().grant, mode);
            a.end_view(v);
            b.receive(&pic(&ao)).unwrap();
            a.receive(&reply).unwrap();
            for p in [&a, &b] {
                assert_eq!(p.info().grant, Mode::Static);
                assert_eq!(p.info().selected, Mode::Static);
                assert_eq!(p.info().exchange, Exchange::Idle);
                assert!(p.mirror().is_none());
            }
        }
    }
}

#[test]
fn invitation_timeout_refusal_simultaneous_and_stale_responses() {
    let (a, ao) = peer();
    let (b, bo) = peer();
    assert!(a.request(Mode::Wallpaper, true));
    b.receive(&pic(&ao)).unwrap();
    let v = b.info().exchange.invite().unwrap();
    assert!(b.respond(v, false));
    a.receive(&pic(&bo)).unwrap();
    assert_eq!(a.info().grant, Mode::Static);
    assert!(a.request(Mode::Live, true));
    b.receive(&pic(&ao)).unwrap();
    a.state.lock().deadline = Some(Instant::now());
    assert_eq!(a.info().grant, Mode::Static);
    b.receive(&pic(&ao)).unwrap();
    assert!(!b.respond(v, true));
    assert_eq!(b.info().exchange, Exchange::Idle);
    assert!(a.request(Mode::Live, true));
    assert!(b.request(Mode::Live, true));
    a.receive(&pic(&bo)).unwrap();
    b.receive(&pic(&ao)).unwrap();
    a.receive(&pic(&bo)).unwrap();
    b.receive(&pic(&ao)).unwrap();
    assert_eq!(a.info().grant, Mode::Static);
    assert_eq!(b.info().grant, Mode::Static);
    assert!(b.receive(&[0, 0, 0, 6, 1, 2, 1]).is_err());
}

#[test]
fn tray_revoke_ends_an_invite_even_if_acceptance_is_in_flight() {
    let (a, ao) = peer();
    let (b, bo) = peer();
    assert!(a.request(Mode::Live, true));
    b.receive(&pic(&ao)).unwrap();
    let v = b.info().exchange.invite().unwrap();
    assert!(b.respond(v, true));
    a.allow(Mode::Static);
    a.receive(&pic(&bo)).unwrap();
    b.receive(&pic(&ao)).unwrap();
    assert_eq!(a.info().exchange, Exchange::Idle);
    assert_eq!(b.info().grant, Mode::Static);
}

#[test]
fn diagnostics_only_between_opted_in_peers_and_never_become_input() {
    use crate::app::tests::{SERIAL, make, pair, wait_for};
    let _guard = SERIAL.lock();
    for mutual in [false, true] {
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = make(dir.path(), "Host", "Windows", 1920, 1080);
        let (client, input) = make(dir.path(), "Guest", "macOS", 1440, 900);
        host.enable_previews();
        client.enable_previews();
        host.measure_link.store(true, Ordering::Relaxed);
        client.measure_link.store(mutual, Ordering::Relaxed);
        pair(&host, &client, "right");
        wait_for(|| host.previews.all().len() == 2 && client.previews.all().len() == 2);
        let samples = || {
            host.session_stats()["peers"][0]["rtt_us"]
                .as_array()
                .unwrap()
                .len()
        };
        if mutual {
            wait_for(|| samples() > 0);
        } else {
            std::thread::sleep(Duration::from_millis(290));
            assert_eq!(samples(), 0);
        }
        for app in [&host, &client] {
            let stats = app.session_stats();
            let peer = &stats["peers"][0];
            if mutual {
                assert_eq!(peer["kx"], "X25519MLKEM768");
                assert!(peer["handshake_us"].as_u64().is_some_and(|us| us > 0));
            } else {
                assert!(peer["kx"].is_null() && peer["handshake_us"].is_null());
            }
        }
        assert!(input.lock().is_empty());
        assert!(host.snapshot().ready && client.snapshot().ready);
        assert_eq!(
            client.session_stats()["peers"][0]["rtt_us"],
            serde_json::json!([])
        );
        client.stop();
        host.stop();
    }
}
#[test]
fn invitation_over_encrypted_link_changes_mode_without_second_setup() {
    use crate::app::tests::{SERIAL, make, pair, wait_for};
    let _guard = SERIAL.lock();
    let dir = tempfile::tempdir().unwrap();
    let (h, _) = make(dir.path(), "Studio", "Windows", 1920, 1080);
    let (c, _) = make(dir.path(), "Notebook", "macOS", 1920, 1080);
    h.enable_previews();
    c.enable_previews();
    pair(&h, &c, "right");
    wait_for(|| h.previews.all().len() == 2 && c.previews.all().len() == 2);
    let a = h
        .previews
        .all()
        .into_iter()
        .find(|p| p.session != 0)
        .unwrap();
    let b = c
        .previews
        .all()
        .into_iter()
        .find(|p| p.session != 0)
        .unwrap();
    for mode in [Mode::Wallpaper, Mode::Live] {
        assert!(a.request(mode, true));
        wait_for(|| matches!(b.info().exchange, Exchange::Incoming(_)));
        let v = b.info().exchange.invite().unwrap();
        assert!(b.respond(v, true));
        wait_for(|| {
            a.visible(true);
            b.visible(true);
            a.info().requested == mode && b.info().requested == mode
        });
        tick(&a);
        tick(&b);
        wait_for(|| a.visible(true).is_some() && b.visible(true).is_some());
        assert!(a.mirror().is_some() && b.mirror().is_some());
    }
    let v = b.info().exchange.invite().unwrap();
    b.end_view(v);
    wait_for(|| a.info().exchange == Exchange::Idle);
    assert!(a.visible(true).is_none() && b.visible(true).is_none());
    assert!(!h.previews.sharing() && !c.previews.sharing());
    c.stop();
    h.stop();
}
