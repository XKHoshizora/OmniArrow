//! Verified reconnection. The console cannot create or reuse a picture grant.
use super::*;
use crate::config::{Continuity, LastConnection, ViewChoice};
use crate::preview::{Exchange, Mode, Peer};

impl Inner {
    pub(super) fn recent_host(&self) -> Option<String> {
        let addr = self.recent_host.as_ref()?;
        (self.run.is_none()
            && self.addresses.contains(addr)
            && self
                .cfg
                .peers
                .iter()
                .any(|d| self.cfg.signatures.contains_key(&d.id)))
        .then(|| addr.clone())
    }
}

pub(super) fn allowed(cfg: &Config, id: &str, pin: &str) -> Option<Mode> {
    let choice = cfg.continuity.views.get(id)?;
    (choice.mode != Mode::Static
        && choice.resume_pin.as_deref() == Some(pin)
        && cfg.signatures.get(id).is_some_and(|v| v == pin))
    .then_some(choice.mode)
}

impl App {
    pub fn continuity(&self) -> Continuity {
        self.inner.lock().cfg.continuity.clone()
    }
    pub fn set_continuity(&self, retry: bool, launch: bool) -> Result<()> {
        let mut i = self.inner.lock();
        let mut cfg = i.cfg.clone();
        cfg.continuity.no_retry = !retry;
        cfg.continuity.on_launch = launch;
        self.commit(&mut i, cfg)?;
        if !retry
            && let Some(r) = &i.run
            && r.reconnecting
        {
            r.live.stop();
        }
        self.finished.notify_all();
        Ok(())
    }
    pub fn resume_desktop(self: &Arc<Self>) -> Result<()> {
        let i = self.inner.lock();
        let cfg = &i.cfg;
        if !i.local.preview || !cfg.continuity.on_launch || i.run.is_some() {
            return Ok(());
        }
        let (action, addr) = match &cfg.continuity.last {
            Some(LastConnection::Host(ip))
                if cfg.peers.iter().any(|d| cfg.signatures.contains_key(&d.id)) =>
            {
                ensure!(i.addresses.contains(ip), tr!(saved_network_missing));
                ("host", ip.clone())
            }
            Some(LastConnection::Receiver { address, id })
                if cfg.hosts.get(address) == Some(id) && cfg.signatures.contains_key(id) =>
            {
                ("join", address.clone())
            }
            _ => return Ok(()),
        };
        drop(i);
        self.perform(
            Command {
                action: action.into(),
                addr,
                ..Default::default()
            },
            true,
        )
    }

    // Quitting keeps the last successfully authenticated destination. An
    // explicit Stop must also suppress restoration on the next app launch.
    pub fn stop_by_user(&self) -> Result<()> {
        let recent_host = self
            .inner
            .lock()
            .run
            .as_ref()
            .filter(|r| r.live.host && r.ready)
            .map(|r| r.live.ip.to_string());
        self.stop();
        let mut i = self.inner.lock();
        i.recent_host = recent_host;
        if i.cfg.continuity.last.is_some() {
            let mut cfg = i.cfg.clone();
            cfg.continuity.last = None;
            self.commit(&mut i, cfg)?;
        }
        Ok(())
    }

    pub fn recent_host(&self) -> Option<String> {
        self.inner.lock().recent_host()
    }

    // An inactive receiver must not block an update indefinitely. Check
    // and cancel under the same lock so a fresh connection cannot be cut.
    pub fn idle_for_install(&self) -> bool {
        let i = self.inner.lock();
        let Some(r) = &i.run else {
            return true;
        };
        if !r.reconnecting || r.ready || r.live.host {
            return false;
        }
        r.live.stop();
        self.finished.notify_all();
        true
    }

    pub(super) fn receive_with_retry(&self, live: &Live, desk: &mut dyn Desktop) -> Result<()> {
        let mut delay = 1;
        loop {
            let result = self.receive(live, desk);
            let paused = matches!(result, Ok(SessionEnd::HostPaused));
            let mut i = self.inner.lock();
            let r = i.run.as_ref().context(tr!(disconnected))?;
            if matches!(result, Ok(SessionEnd::Disconnect)) {
                // Respect a deliberate per-device disconnect across an app
                // restart. Leave pairing, layout and launch preferences alone.
                if let Some(LastConnection::Receiver { address, id }) = &i.cfg.continuity.last
                    && address == &live.ip.to_string()
                    && r.controller.as_ref().is_some_and(|d| d.id == *id)
                {
                    let mut cfg = i.cfg.clone();
                    cfg.continuity.last = None;
                    self.commit(&mut i, cfg)?;
                }
                return Ok(());
            }
            // Retry only a verified receiver's transport. Do not turn a failed
            // pairing, changed identity, or an input permission error into a retry.
            let network = result
                .as_ref()
                .err()
                .and_then(|e| e.downcast_ref::<std::io::Error>())
                .is_some_and(|e| {
                    matches!(
                        e.kind(),
                        ErrorKind::TimedOut
                            | ErrorKind::WouldBlock
                            | ErrorKind::ConnectionRefused
                            | ErrorKind::ConnectionReset
                            | ErrorKind::ConnectionAborted
                            | ErrorKind::UnexpectedEof
                            | ErrorKind::BrokenPipe
                            | ErrorKind::NotConnected
                            | ErrorKind::NetworkDown
                            | ErrorKind::NetworkUnreachable
                            | ErrorKind::HostUnreachable
                    )
                });
            if live.stopped()
                || i.cfg.continuity.no_retry
                || !(network || paused)
                || (!r.ready && !r.reconnecting)
                || !i
                    .cfg
                    .hosts
                    .get(&live.ip.to_string())
                    .is_some_and(|id| i.cfg.signatures.contains_key(id))
            {
                return result.map(|_| ());
            }
            let r = i.run.as_mut().unwrap();
            if r.ready {
                delay = 1;
                r.host_paused = paused;
            }
            r.ready = false;
            r.controller = None;
            r.reconnecting = true;
            *live.received.lock() = None;
            let waiting = r.host_paused;
            let until = Instant::now() + Duration::from_secs(delay);
            while !live.stopped() && Instant::now() < until {
                self.finished.wait_until(&mut i, until);
            }
            if live.stopped() {
                return Ok(());
            }
            // A stopped host may resume at any moment. Only contact its
            // saved address. Back off further during an actual outage.
            delay = (delay * 2).min(if waiting { 4 } else { 20 });
            drop(i);
            desk.prepare_receiver()?;
        }
    }

    pub(super) fn open_view(
        &self,
        l: &Live,
        session: &Session,
        out: &Arc<Outbox>,
    ) -> Option<Arc<Peer>> {
        let i = self.inner.lock();
        let peer = self.previews.connect(&session.peer, out, l.me.preview)?;
        if let Some(mode) = session.resume_view
            && !l.stopped()
            && allowed(&i.cfg, &peer.device.id, &session.signature_pin) == Some(mode)
        {
            peer.resume_mutual(mode);
        }
        Some(peer)
    }

    // The optional selection is committed only after a new mutual request
    // actually succeeded. A declined invitation cannot grant future access.
    pub fn remember_view(&self, peer: &Arc<Peer>, mode: Mode, auto: bool) -> Result<()> {
        let mut i = self.inner.lock();
        let id = &peer.device.id;
        ensure!(
            peer.session != 0
                && mode != Mode::Static
                && self.previews.all().iter().any(|v| Arc::ptr_eq(v, peer))
                && matches!(peer.info().exchange, Exchange::Active(v) if v.mutual && v.mode == mode),
            tr!(disconnected)
        );
        let mut cfg = i.cfg.clone();
        let pin = cfg.signatures.get(id).context(tr!(verify_again))?.clone();
        cfg.continuity.views.insert(
            id.clone(),
            ViewChoice {
                name: peer.device.name.clone(),
                mode,
                resume_pin: auto.then_some(pin),
            },
        );
        self.commit(&mut i, cfg)
    }

    pub fn revoke_view(&self, id: &str) -> Result<()> {
        let saved = self.forget_resume(id);
        for peer in self
            .previews
            .all()
            .iter()
            .filter(|p| p.session != 0 && p.device.id == id)
        {
            peer.allow(Mode::Static);
        }
        saved
    }
    pub fn forget_resume(&self, id: &str) -> Result<()> {
        let mut i = self.inner.lock();
        let mut cfg = i.cfg.clone();
        let changed = cfg
            .continuity
            .views
            .get_mut(id)
            .is_some_and(|v| v.resume_pin.take().is_some());
        if changed {
            i.cfg.continuity.views.clone_from(&cfg.continuity.views);
            self.commit(&mut i, cfg)?;
        }
        Ok(())
    }

    // Cancel all current grants (including dormant outgoing proposals) before
    // doing disk I/O. Receive-only sessions, local-only previews and stored
    // choices for unrelated devices are not part of this action.
    pub fn stop_connected_sends(&self) -> Result<()> {
        let mut i = self.inner.lock();
        let mut changed = false;
        for peer in self.previews.all().into_iter().filter(|p| p.session != 0) {
            if peer.allow(Mode::Static)
                && let Some(choice) = i.cfg.continuity.views.get_mut(&peer.device.id)
            {
                changed |= choice.resume_pin.take().is_some();
            }
        }
        if changed {
            i.cfg.save(&self.path).context(tr!(save_device_error))?;
        }
        Ok(())
    }

    #[cfg(any(windows, target_os = "macos"))]
    pub fn revoke_views(&self) {
        let mut i = self.inner.lock();
        for peer in self.previews.all().into_iter().filter(|p| p.session != 0) {
            peer.allow(Mode::Static);
        }
        let mut changed = false;
        for v in i.cfg.continuity.views.values_mut() {
            changed |= v.resume_pin.take().is_some();
        }
        if changed && i.cfg.save(&self.path).is_err() {
            i.problem = tr!(save_device_error).into();
        }
    }
}
