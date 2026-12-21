use super::*;
use crate::preview::{Exchange, Mode, Peer};

fn peer(a: &App) -> Arc<Peer> {
    a.previews
        .all()
        .into_iter()
        .find(|v| v.session != 0)
        .unwrap()
}

struct Desk {
    host: Arc<App>,
    remote: Arc<App>,
    folder: tempfile::TempDir,
}

impl Desk {
    fn paired() -> Self {
        let folder = tempdir().unwrap();
        let (host, _) = make(folder.path(), "Desk", "Windows", 1920, 1080);
        let (remote, _) = make(folder.path(), "Laptop", "macOS", 1440, 900);
        host.enable_previews();
        remote.enable_previews();
        pair(&host, &remote, "right");
        let desk = Self {
            host,
            remote,
            folder,
        };
        desk.ready();
        desk
    }
    fn ready(&self) {
        wait_for(|| {
            self.host.previews.all().len() == 2
                && self.remote.previews.all().len() == 2
                && self.remote.snapshot().ready
                && self.host.snapshot().devices[0].online
        });
        assert!(self.host.snapshot().pair.is_none() && self.remote.snapshot().pair.is_none());
    }
    fn grant(&self, mode: Mode, a: bool, b: bool) {
        let local = peer(&self.host);
        let other = peer(&self.remote);
        assert!(local.request(mode, true));
        wait_for(|| matches!(other.info().exchange, Exchange::Incoming(_)));
        assert!(other.respond(other.info().exchange.invite().unwrap(), true));
        wait_for(|| matches!(local.info().exchange, Exchange::Active(_)));
        self.host.remember_view(&local, mode, a).unwrap();
        self.remote.remember_view(&other, mode, b).unwrap();
    }
    fn unplug(&self) {
        let old = peer(&self.remote);
        let socket = self
            .remote
            .inner
            .lock()
            .run
            .as_ref()
            .unwrap()
            .live
            .streams
            .lock()[0]
            .upgrade()
            .unwrap();
        socket.shutdown(Shutdown::Both).unwrap();
        wait_for(|| self.remote.snapshot().reconnecting || self.remote.snapshot().role == "idle");
        assert_eq!(old.info().grant, Mode::Static);
        assert!(!self.remote.snapshot().ready);
    }
    fn relaunch(&mut self) {
        self.remote.stop();
        self.host.stop();
        let (host, _) = make(self.folder.path(), "Desk", "Windows", 1920, 1080);
        let (remote, _) = make(self.folder.path(), "Laptop", "macOS", 1440, 900);
        self.host = host;
        self.remote = remote;
        for side in [&self.host, &self.remote] {
            side.enable_previews();
            side.resume_desktop().unwrap();
        }
    }
}
impl Drop for Desk {
    fn drop(&mut self) {
        self.remote.stop();
        self.host.stop();
    }
}

#[test]
fn default_retry_handles_transport_loss_and_a_host_restart() {
    let _guard = SERIAL.lock();
    let d = Desk::paired();
    let prev = peer(&d.remote).session;
    d.unplug();
    d.ready();
    assert_ne!(peer(&d.remote).session, prev);
    assert!(!d.host.previews.sharing() && !d.remote.previews.sharing());
    d.host.stop_by_user().unwrap();
    wait_for(|| d.remote.snapshot().host_paused);
    let paused = d.remote.snapshot();
    assert!(paused.reconnecting && !paused.ready && paused.controller.is_none());
    assert!(paused.receiver_offset.is_none() && paused.problem.is_empty());
    assert!(d.remote.previews.all().iter().all(|p| p.session == 0));
    assert!(d.host.continuity().last.is_none());
    assert_eq!(d.host.recent_host().as_deref(), Some(IP));
    do_it(&d.host, json!({"action":"host","addr":IP}));
    d.ready();
    assert!(!d.remote.snapshot().host_paused && !d.remote.snapshot().reconnecting);
    assert!(!d.remote.idle_for_install());
    assert!(d.remote.snapshot().ready);
}

#[test]
fn two_receivers_follow_one_host_and_can_cancel_independently() {
    let _guard = SERIAL.lock();
    let d = Desk::paired();
    let (second, _) = make(d.folder.path(), "Other", "Linux", 1280, 720);
    second.enable_previews();
    let other_id = pair(&d.host, &second, "left");
    let layout = d.host.snapshot().positions;
    d.host.stop_by_user().unwrap();
    wait_for(|| {
        [d.remote.as_ref(), second.as_ref()].iter().all(|a| {
            let s = a.snapshot();
            s.host_paused && !s.ready && s.pair.is_none()
        })
    });
    do_it(&d.host, json!({"action":"host","addr":IP}));
    wait_for(|| {
        d.host
            .snapshot()
            .devices
            .iter()
            .filter(|p| p.online)
            .count()
            == 2
            && d.remote.snapshot().ready
            && second.snapshot().ready
    });
    assert_eq!(layout, d.host.snapshot().positions);
    d.host.stop_by_user().unwrap();
    wait_for(|| second.snapshot().host_paused && d.remote.snapshot().host_paused);
    d.remote.stop_by_user().unwrap();
    do_it(&d.host, json!({"action":"host","addr":IP}));
    wait_for(|| second.snapshot().ready && d.host.snapshot().devices.iter().any(|p| p.online));
    assert_eq!(d.remote.snapshot().role, "idle");
    assert!(d.remote.continuity().last.is_none());
    assert_eq!(
        d.host
            .snapshot()
            .devices
            .iter()
            .filter(|p| p.online)
            .count(),
        1
    );
    do_it(&d.host, json!({"action":"forget","id":other_id}));
    wait_for(|| second.snapshot().role == "idle");
    assert!(!second.snapshot().reconnecting);
    second.stop();
}

#[test]
fn local_click_after_two_receivers_resume_releases_only_the_remote_keyboard() {
    let _guard = SERIAL.lock();
    let d = Desk::paired();
    let (linux, events) = make(d.folder.path(), "Arm", "Linux", 1920, 1280);
    let id = pair(&d.host, &linux, "down");
    d.host.stop_by_user().unwrap();
    wait_for(|| linux.snapshot().host_paused && d.remote.snapshot().host_paused);
    do_it(&d.host, json!({"action":"host","addr":IP}));
    wait_for(|| {
        linux.snapshot().ready
            && d.remote.snapshot().ready
            && d.host
                .snapshot()
                .devices
                .iter()
                .filter(|p| p.online)
                .count()
                == 2
    });
    let host = linux.snapshot().controller.unwrap().id;
    let shared = router(&d.host);
    for mode in [Follow::Smart, Follow::Click, Follow::Always] {
        do_it(&d.host, json!({"action":"mode","mode":mode}));
        wait_for(|| linux.snapshot().mode == mode);
        events.lock().clear();
        {
            let mut r = shared.lock();
            assert!(r.motion(960, 1079, 0, 10));
            for down in [true, false] {
                assert!(r.input(Event::Button(1, down)));
            }
            assert!(r.input(Event::Key(30, true)));
            assert_eq!(r.focus.keyboard, id);
        }
        wait_for(|| {
            linux.snapshot().focus.keyboard == LOCAL
                && events.lock().last() == Some(&Event::Key(30, true))
        });
        {
            let mut r = shared.lock();
            assert!(r.motion(0, 0, 0, -16));
            assert!(r.poll().2.is_some());
            for down in [true, false] {
                assert!(!r.input(Event::Button(1, down)));
            }
            assert_eq!(r.focus.keyboard, LOCAL);
            assert!(r.input(Event::Key(30, false)));
            for down in [true, false] {
                assert!(!r.input(Event::Key(31, down)));
            }
        }
        wait_for(|| {
            linux.snapshot().focus.keyboard == host
                && d.remote.snapshot().focus.keyboard == host
                && events.lock().last() == Some(&Event::Key(30, false))
        });
        assert!(matches!(
            events.lock().as_slice(),
            [
                Event::Move(..),
                Event::Button(1, true),
                Event::Button(1, false),
                Event::Key(30, true),
                Event::Key(30, false)
            ]
        ));
    }
    linux.stop();
}

#[test]
fn forgotten_while_paused_releases_receiver_and_does_not_take_an_invite() {
    let _guard = SERIAL.lock();
    for invitation in [false, true] {
        let d = Desk::paired();
        let other = d.host.snapshot().devices[0].id.clone();
        d.host.stop_by_user().unwrap();
        wait_for(|| d.remote.snapshot().host_paused);
        do_it(&d.host, json!({"action":"forget","id":other}));
        assert!(d.host.snapshot().recent_host.is_none());
        if invitation {
            do_it(&d.host, json!({"action":"invite","addr":IP,"side":"left"}));
        } else {
            do_it(&d.host, json!({"action":"host","addr":IP}));
        }
        wait_for(|| d.remote.snapshot().role == "idle");
        let s = d.host.snapshot();
        assert_eq!(s.invite == "left", invitation);
        assert!(s.pair.is_none() && s.devices.is_empty());
        let remote = d.remote.snapshot();
        assert!(!remote.ready && !remote.reconnecting && remote.pair.is_none());
        assert!(!remote.problem.is_empty());
    }
}

#[test]
fn console_can_pause_and_resume_without_enabling_images_or_startup() {
    let _guard = SERIAL.lock();
    let folder = tempdir().unwrap();
    let (host, _) = make(folder.path(), "Host", "Windows", 1920, 1080);
    let (remote, _) = make(folder.path(), "Peer", "macOS", 1440, 900);
    let d = Desk {
        host,
        remote,
        folder,
    };
    pair(&d.host, &d.remote, "right");
    do_it(&d.host, json!({"action":"stop"}));
    wait_for(|| d.remote.snapshot().host_paused);
    let last = d.host.snapshot().recent_host.unwrap();
    do_it(&d.host, json!({"action":"host","addr":last}));
    wait_for(|| d.remote.snapshot().ready);
    for app in [&d.host, &d.remote] {
        let s = app.snapshot();
        assert!(s.pair.is_none() && !s.local.preview && s.retry);
        assert!(app.previews.all().is_empty() && app.continuity().last.is_none());
    }
    do_it(&d.host, json!({"action":"stop"}));
    wait_for(|| d.remote.snapshot().host_paused);
    do_it(&d.remote, json!({"action":"retry","retry":false}));
    wait_for(|| d.remote.snapshot().role == "idle");
    assert!(!d.remote.snapshot().retry && !d.remote.continuity().on_launch);
}

#[test]
fn opting_out_or_installing_cancels_host_wait() {
    let _guard = SERIAL.lock();
    let d = Desk::paired();
    d.remote.set_continuity(false, false).unwrap();
    d.host.stop_by_user().unwrap();
    wait_for(|| d.remote.snapshot().role == "idle");
    assert!(d.remote.snapshot().problem.is_empty());
    d.remote.set_continuity(true, false).unwrap();
    do_it(&d.host, json!({"action":"host","addr":IP}));
    wait_for(|| d.host.snapshot().ready);
    join(&d.remote);
    d.ready();
    d.host.stop_by_user().unwrap();
    wait_for(|| d.remote.snapshot().host_paused);
    assert!(d.remote.idle_for_install());
    wait_for(|| d.remote.snapshot().role == "idle");
    assert!(d.remote.continuity().last.is_some());
}

#[test]
fn only_matching_mutual_opt_in_survives_reconnect_and_revocation_is_durable() {
    let _guard = SERIAL.lock();
    let mut d = Desk::paired();
    d.grant(Mode::Live, true, false);
    d.unplug();
    d.ready();
    assert!(!d.host.previews.sharing() && !d.remote.previews.sharing());
    d.grant(Mode::Wallpaper, true, true);
    for side in [&d.host, &d.remote] {
        side.set_continuity(true, true).unwrap();
    }
    let layout = d.host.snapshot().positions;
    d.relaunch();
    d.ready();
    assert_eq!(d.host.snapshot().positions, layout);
    for side in [&d.host, &d.remote] {
        let i = peer(side).info();
        assert_eq!(i.grant, Mode::Wallpaper);
        assert_eq!(i.selected, Mode::Wallpaper);
        assert!(matches!(i.exchange, Exchange::Active(_)));
    }
    let id = peer(&d.host).device.id.clone();
    d.host.revoke_view(&id).unwrap();
    wait_for(|| !d.remote.previews.sharing());
    d.relaunch();
    d.ready();
    assert!(!d.host.previews.sharing() && !d.remote.previews.sharing());
    assert!(d.host.continuity().views[&id].resume_pin.is_none());
    d.host
        .command(Command {
            action: "forget".into(),
            id,
            ..Default::default()
        })
        .unwrap();
    assert!(d.host.continuity().views.is_empty());
    assert!(d.host.continuity().last.is_none());
}

#[test]
fn retry_can_be_disabled_and_launch_is_opt_in() {
    let _guard = SERIAL.lock();
    let mut d = Desk::paired();
    d.remote.set_continuity(false, false).unwrap();
    d.unplug();
    wait_for(|| d.remote.snapshot().role == "idle");
    d.relaunch();
    assert!(d.remote.continuity().no_retry);
    assert_eq!(d.remote.snapshot().role, "idle");
    assert_eq!(d.host.snapshot().role, "idle");
}

#[test]
fn network_wait_can_be_cancelled_and_stays_cancelled_across_launch() {
    let _guard = SERIAL.lock();
    let d = Desk::paired();
    d.remote.set_continuity(true, true).unwrap();
    d.unplug();
    d.remote.stop_by_user().unwrap();
    d.remote.resume_desktop().unwrap();
    assert_eq!(d.remote.snapshot().role, "idle");
    assert!(d.remote.continuity().last.is_none());
}

#[test]
fn mismatched_modes_and_receive_only_are_never_resumed() {
    let _guard = SERIAL.lock();
    let d = Desk::paired();
    d.grant(Mode::Wallpaper, true, true);
    let host_id = peer(&d.remote).device.id.clone();
    d.remote
        .inner
        .lock()
        .cfg
        .continuity
        .views
        .get_mut(&host_id)
        .unwrap()
        .mode = Mode::Live;
    d.unplug();
    d.ready();
    for side in [&d.host, &d.remote] {
        assert_eq!(peer(side).info().exchange, Exchange::Idle);
        assert!(!side.previews.sharing());
    }
    d.grant(Mode::Live, true, true);
    d.remote.forget_resume(&host_id).unwrap();
    let receiver = peer(&d.remote);
    let sender = peer(&d.host);
    assert!(receiver.request(Mode::Wallpaper, false));
    wait_for(|| matches!(sender.info().exchange, Exchange::Incoming(_)));
    assert!(sender.respond(sender.info().exchange.invite().unwrap(), true));
    wait_for(|| matches!(receiver.info().exchange, Exchange::Active(_)));
    assert!(
        d.remote
            .remember_view(&receiver, Mode::Wallpaper, true)
            .is_err()
    );
    assert!(d.remote.continuity().views[&host_id].resume_pin.is_none());
    d.unplug();
    d.ready();
    assert!(!d.host.previews.sharing() && !d.remote.previews.sharing());
}

#[test]
fn changed_identity_stops_unattended_reconnect() {
    let _guard = SERIAL.lock();
    let d = Desk::paired();
    d.grant(Mode::Live, true, true);
    let id = peer(&d.remote).device.id.clone();
    d.unplug();
    d.remote
        .inner
        .lock()
        .cfg
        .signatures
        .insert(id, "a".repeat(64));
    wait_for(|| d.remote.snapshot().role == "idle");
    assert!(d.remote.snapshot().pair.is_none() && d.host.snapshot().pair.is_none());
    assert!(!d.host.previews.sharing() && !d.remote.previews.sharing());
}

#[test]
fn grant_requires_both_saved_keys_and_matching_mode() {
    let _guard = SERIAL.lock();
    let d = Desk::paired();
    let p = peer(&d.remote);
    assert!(d.remote.remember_view(&p, Mode::Live, true).is_err());
    d.grant(Mode::Wallpaper, true, true);
    assert!(d.remote.remember_view(&p, Mode::Live, true).is_err());
    let id = &p.device.id;
    let mut cfg = d.remote.inner.lock().cfg.clone();
    let pin = cfg.signatures[id].clone();
    assert_eq!(
        super::super::continuity::allowed(&cfg, id, &pin),
        Some(Mode::Wallpaper)
    );
    cfg.signatures.insert(id.clone(), "a".repeat(64));
    assert_eq!(super::super::continuity::allowed(&cfg, id, &pin), None);
    assert_eq!(
        super::super::continuity::allowed(&cfg, id, &"a".repeat(64)),
        None
    );
}

#[test]
fn disconnect_keeps_trust_but_never_auto_rejoins_on_launch() {
    let _guard = SERIAL.lock();
    let mut d = Desk::paired();
    d.remote.set_continuity(true, true).unwrap();
    d.host.set_continuity(true, true).unwrap();
    let id = d.host.snapshot().devices[0].id.clone();
    assert!(d.remote.continuity().last.is_some());
    do_it(&d.host, json!({"action":"disconnect","id":id}));
    wait_for(|| d.remote.snapshot().role == "idle");
    assert!(d.remote.continuity().on_launch);
    assert!(d.remote.continuity().last.is_none());
    d.relaunch();
    wait_for(|| d.host.snapshot().ready);
    assert_eq!(d.remote.snapshot().role, "idle");
    assert_eq!(d.remote.snapshot().hosts.len(), 1);
    join(&d.remote);
    d.ready();
    assert_eq!(d.host.snapshot().devices[0].id, id);
}
