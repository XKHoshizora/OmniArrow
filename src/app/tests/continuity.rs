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
fn default_retry_recovers_transport_but_manual_stop_stays_idle() {
    let _guard = SERIAL.lock();
    let d = Desk::paired();
    let prev = peer(&d.remote).session;
    d.unplug();
    d.ready();
    assert_ne!(peer(&d.remote).session, prev);
    assert!(!d.host.previews.sharing() && !d.remote.previews.sharing());
    d.host.stop_by_user().unwrap();
    wait_for(|| d.remote.snapshot().role == "idle");
    assert!(d.host.continuity().last.is_none());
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
