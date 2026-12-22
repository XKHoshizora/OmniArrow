use crate::{
    activity::{LinkEffect, Traffic},
    config::Config,
    layout::{self, Position, Positions},
    link::{self, Session},
    native::{self, Desktop, Receiver},
    router::*,
};
use anyhow::{Context, Result, bail, ensure};
use parking_lot::{Condvar, Mutex};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::ErrorKind,
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const PORT: u16 = 44171;
mod cadence;
mod continuity;
type Factory = Arc<dyn Fn() -> Result<Box<dyn Desktop>> + Send + Sync>;

fn connection_problem(kind: ErrorKind, os: &str) -> String {
    let hint = match kind {
        ErrorKind::ConnectionRefused => tr!(refused),
        ErrorKind::PermissionDenied => tr!(network_denied),
        ErrorKind::NetworkUnreachable | ErrorKind::HostUnreachable => {
            tr!(unreachable)
        }
        ErrorKind::TimedOut => tr!(timeout),
        _ => tr!(connect_error),
    };
    let mut message = format!("{hint}（TCP {PORT}）");
    if os == "macOS" && kind != ErrorKind::ConnectionRefused {
        message.push_str(tr!(mac_network));
    }
    message
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Command {
    pub action: String,
    pub language: Option<crate::i18n::Language>,
    pub addr: String,
    pub name: String,
    pub id: String,
    pub code: String,
    pub side: String,
    pub which: String,
    pub retry: Option<bool>,
    pub position: Option<Position>,
    pub split: bool,
    pub mode: Option<Follow>,
    pub link_effect: Option<LinkEffect>,
}

#[derive(Clone, serde::Serialize)]
pub struct Pending {
    pub upgrading: bool,
    pub peer: Device,
    pub code: String,
    pub side: String,
    pub approved: bool,
}

#[derive(Clone, serde::Serialize)]
pub struct Snapshot {
    pub language: crate::i18n::Language,
    pub locale: crate::i18n::Language,
    pub local: Device,
    pub devices: Vec<Device>,
    pub positions: Positions,
    pub paused: std::collections::BTreeSet<String>,
    pub receiver_paused: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    pub addresses: Vec<String>,
    pub hosts: Vec<String>,
    pub role: &'static str,
    pub address: String,
    pub locator: Option<String>,
    pub ready: bool,
    pub reconnecting: bool,
    pub host_paused: bool,
    pub retry: bool,
    pub recent_host: Option<String>,
    pub focus: Focus,
    pub problem: String,
    pub mode: Follow,
    pub link_effect: LinkEffect,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub traffic: BTreeMap<String, Traffic>,
    pub invite: String,
    pub remaining: u64,
    pub pair: Option<Pending>,
    pub controller: Option<Device>,
    pub receiver_offset: Option<Position>,
}

impl Snapshot {
    pub fn accepts_input(&self, id: &str) -> bool {
        id == LOCAL
            || (!self.paused.contains(id) && self.devices.iter().any(|d| d.id == id && d.online))
    }

    /// Draw inactive links only as hints. A paused or offline machine must
    /// never become an intermediate stop in the active routing graph.
    pub fn connections(&self, map: &Positions) -> Vec<layout::Link> {
        if self.role == "receiver" {
            return Vec::new();
        }
        let active = |id: &str| self.accepts_input(id);
        let mut links = layout::Routes::from(map, active).links;
        if map.keys().any(|id| !active(id)) {
            links.extend(
                layout::Routes::from(map, |_| true)
                    .links
                    .into_iter()
                    .filter(|l| !active(&l.a) || !active(&l.b)),
            );
        }
        links
    }
}

pub struct App {
    pub previews: crate::preview::Hub,
    pub measure_link: AtomicBool,
    cadence: Mutex<cadence::Cadence>,
    path: PathBuf,
    open: Factory,
    inner: Mutex<Inner>,
    finished: Condvar,
}
struct Inner {
    cfg: Config,
    comparison: Option<LinkEffect>,
    history: layout::History,
    local: Device,
    addresses: Vec<String>,
    problem: String,
    run: Option<Run>,
    // A stopped host may restart on the same interface with one click.
    // Never restore this shortcut across a process or a network change.
    recent_host: Option<String>,
}
struct Run {
    live: Arc<Live>,
    // A view is optional. The authenticated transport exists even when
    // previews are disabled, including in the local maintenance console.
    connections: BTreeMap<String, Weak<Outbox>>,
    ready: bool,
    reconnecting: bool,
    host_paused: bool,
    controller: Option<Device>,
    invite: Option<(String, Instant)>,
    pending: Option<Pair>,
}
struct Pair {
    upgrading: bool,
    device: Device,
    code: String,
    answer: Arc<AtomicU8>,
}

// The native input thread takes only the router lock. UI and connection
// threads may lock Inner before Router, never in the other order.
struct Live {
    host: bool,
    ip: Ipv4Addr,
    me: Device,
    router: Shared,
    received: Mutex<Option<Board>>,
    stopped: AtomicBool,
    streams: Mutex<Vec<Weak<TcpStream>>>,
}
impl Live {
    fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
    fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        for s in self.streams.lock().iter().filter_map(Weak::upgrade) {
            let _ = s.shutdown(Shutdown::Both);
        }
    }
    fn track(&self, s: TcpStream) -> Result<Arc<TcpStream>> {
        // Winsock inherits the listener's nonblocking mode on accept.
        // Each established session uses blocking I/O with bounded timeouts.
        s.set_nonblocking(false)?;
        let mut streams = self.streams.lock();
        streams.retain(|w| w.strong_count() > 0);
        ensure!(!self.stopped() && streams.len() < 10, tr!(too_many));
        let stream = Arc::new(s);
        streams.push(Arc::downgrade(&stream));
        Ok(stream)
    }
}

fn lan(ip: Ipv4Addr) -> bool {
    ip.is_private() || cfg!(test) && ip.is_loopback()
}
fn interfaces() -> Vec<String> {
    let mut list = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.ip() {
            std::net::IpAddr::V4(ip) if ip.is_private() => Some(ip.to_string()),
            _ => None,
        })
        .collect::<Vec<_>>();
    list.sort();
    list.dedup();
    // Ask the OS for the preferred source address. UDP connect does not send
    // packets. No multicast service, discovery probe or internet dependency.
    if let Ok(addr) = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|s| {
        s.connect((Ipv4Addr::new(192, 0, 2, 1), 9))?;
        s.local_addr()
    }) {
        let preferred = addr.ip().to_string();
        list.sort_by_key(|ip| ip != &preferred);
    }
    list
}

impl App {
    pub fn new(path: PathBuf) -> Result<Arc<Self>> {
        Self::with_desktop(path, Arc::new(native::open), native::OS, interfaces())
    }
    fn with_desktop(
        path: PathBuf,
        open: Factory,
        os: &str,
        addresses: Vec<String>,
    ) -> Result<Arc<Self>> {
        let cfg = Config::load(&path)?;
        let mut local = Device {
            id: LOCAL.into(),
            name: cfg.name.clone(),
            os: os.into(),
            online: true,
            ..Default::default()
        };
        let mut problem = String::new();
        match open() {
            Ok(d) => (local.w, local.h) = d.size(),
            Err(err) => problem = err.to_string(),
        }
        Ok(Arc::new(Self {
            previews: Default::default(),
            measure_link: AtomicBool::new(false),
            cadence: Default::default(),
            path,
            open,
            finished: Condvar::new(),
            inner: Mutex::new(Inner {
                cfg,
                comparison: None,
                history: Default::default(),
                local,
                problem,
                addresses,
                run: None,
                recent_host: None,
            }),
        }))
    }
    pub fn enable_previews(&self) {
        let mut i = self.inner.lock();
        i.local.preview = true;
        i.local.view_invites = true;
        self.previews.local(i.local.clone());
    }
    pub fn state(&self) -> Value {
        let s = self.snapshot();
        let mut state = json!(s);
        state["links"] = json!(s.connections(&s.positions));
        state["custom_layout"] = json!(s.positions != layout::aligned(&s.devices));
        state
    }

    // Both front ends see the same public state. The device key stays private.
    pub fn session_stats(&self) -> serde_json::Value {
        let (crossings, ready, inviting, pending) = self
            .inner
            .lock()
            .run
            .as_ref()
            .map(|r| {
                (
                    r.live.router.lock().crossings,
                    r.ready,
                    r.invite
                        .as_ref()
                        .is_some_and(|(_, until)| *until > Instant::now()),
                    r.pending.is_some(),
                )
            })
            .unwrap_or_default();
        let peers: Vec<_> = self
            .previews
            .all()
            .iter()
            .filter(|p| p.session != 0)
            .map(|p| p.counts())
            .collect();
        let display = self.cadence.lock().take();
        serde_json::json!({"crossings":crossings,"ready":ready,"inviting":inviting,"pending":pending,"peers":peers,"display":display})
    }
    pub fn snapshot(&self) -> Snapshot {
        let i = self.inner.lock();
        let mut s = Snapshot {
            language: crate::i18n::preference(),
            locale: crate::i18n::current(),
            local: i.local.clone(),
            devices: i.cfg.peers.clone(),
            positions: i.cfg.positions.clone(),
            paused: i.cfg.paused.clone(),
            receiver_paused: false,
            can_undo: i.history.can_undo(),
            can_redo: i.history.can_redo(),
            addresses: i.addresses.clone(),
            hosts: i.cfg.hosts.keys().cloned().collect(),
            role: "idle",
            address: String::new(),
            locator: None,
            ready: false,
            reconnecting: false,
            host_paused: false,
            retry: !i.cfg.continuity.no_retry,
            recent_host: i.recent_host(),
            focus: Focus::default(),
            problem: i.problem.clone(),
            mode: i.cfg.follow,
            link_effect: i.link_effect(),
            traffic: BTreeMap::new(),
            invite: String::new(),
            remaining: 0,
            pair: None,
            controller: None,
            receiver_offset: None,
        };
        if let Some(r) = &i.run {
            s.role = if r.live.host { "host" } else { "receiver" };
            s.address = r.live.ip.to_string();
            s.ready = r.ready;
            s.reconnecting = r.reconnecting;
            s.host_paused = r.host_paused;
            s.controller = r.controller.clone();
            let now = Instant::now();
            if let Some((side, until)) = &r.invite
                && *until > now
            {
                s.invite = side.clone();
                s.locator = crate::connect_code::encode(&s.address);
                s.remaining = until.duration_since(now).as_secs() + 1;
            }
            s.pair = r.pending.as_ref().map(|p| Pending {
                upgrading: p.upgrading,
                side: p.device.side.clone(),
                peer: p.device.clone(),
                code: p.code.clone(),
                approved: p.answer.load(Ordering::Acquire) == link::YES,
            });
            let router = r.live.router.lock();
            (s.local.w, s.local.h) = router.geometry().size();
            s.focus = router.focus.clone();
            #[cfg(windows)]
            if s.problem.is_empty()
                && let Some(reason) = router.recovery()
            {
                use crate::router::Recovery;
                s.problem = match reason {
                    Recovery::Keyboard => tr!(input_recovered),
                    Recovery::Pointer => tr!(cursor_returned),
                    Recovery::Retrying => tr!(input_retrying),
                    Recovery::MouseGap => tr!(mouse_recovered),
                }
                .into();
            }
            if s.problem.is_empty() && router.recently_released_keys() {
                s.problem = tr!(keys_expired).into();
            }
            if let Some(controller) = &mut s.controller
                && let Some(board) = *r.live.received.lock()
            {
                if let Some((w, h)) = board.host_size {
                    (controller.w, controller.h) = (w, h);
                }
                s.receiver_offset = Some(board.offset);
                s.receiver_paused = board.paused;
                s.focus = board.focus(&controller.id);
                s.mode = board.mode;
            }
            for d in &mut s.devices {
                d.online = router.online(&d.id);
                if let Some(size) = router.size_of(&d.id) {
                    (d.w, d.h) = size;
                }
            }
            drop(router);
            if s.link_effect == LinkEffect::Traffic && s.ready && !r.live.stopped() {
                for (id, weak) in &r.connections {
                    let live = if r.live.host {
                        s.devices.iter().any(|d| &d.id == id && d.online)
                    } else {
                        s.controller.as_ref().is_some_and(|d| &d.id == id)
                    };
                    if live
                        && let Some(out) = weak.upgrade()
                        && let Some(mut recent) = out.activity.sample()
                    {
                        // An old host layout on this receiver must not mask
                        // activity from the current host after a role swap.
                        recent.input &= if r.live.host {
                            !s.paused.contains(id)
                        } else {
                            !s.receiver_paused
                        };
                        if recent == Traffic::default() {
                            continue;
                        }
                        s.traffic.insert(id.clone(), recent);
                    }
                }
            }
        }
        s
    }
    fn commit(&self, i: &mut Inner, cfg: Config) -> Result<()> {
        cfg.save(&self.path).context(tr!(save_device_error))?;
        i.cfg = cfg;
        Ok(())
    }

    // This is intentionally not an app/console command. Only the Windows
    // preferences surface can ask for a new, session-scoped UAC prompt.
    #[cfg(windows)]
    pub(crate) fn compatibility(&self) -> crate::router::relay::Mode {
        if crate::native::running_elevated() {
            return crate::router::relay::Mode::ElevatedApp;
        }
        self.inner
            .lock()
            .run
            .as_ref()
            .filter(|r| r.live.host)
            .map_or_else(Default::default, |r| {
                r.live.router.lock().compatibility_display()
            })
    }

    #[cfg(windows)]
    pub(crate) fn set_compatibility(&self, enable: bool) -> Result<()> {
        ensure!(
            !enable || !crate::native::running_elevated(),
            tr!(compat_elevated)
        );
        let i = self.inner.lock();
        let run = i
            .run
            .as_ref()
            .filter(|r| r.live.host && r.ready && !r.live.stopped())
            .context(tr!(compat_host))?;
        run.live.router.lock().request_compatibility(enable)
    }

    pub fn stop(&self) {
        let mut i = self.inner.lock();
        let Some(live) = i.run.as_ref().map(|run| run.live.clone()) else {
            return;
        };
        // Allow the normal encrypted writer to signal an intentional stop.
        // Never hold up shutdown on an unresponsive peer.
        if live.host && live.router.lock().finish() {
            self.finished.wait_for(&mut i, Duration::from_millis(180));
        }
        live.stop();
        self.finished.notify_all();
        while i.run.as_ref().is_some_and(|r| Arc::ptr_eq(&live, &r.live)) {
            self.finished.wait(&mut i)
        }
    }

    pub fn command(self: &Arc<Self>, c: Command) -> Result<()> {
        self.perform(c, false)
    }

    fn perform(self: &Arc<Self>, c: Command, automatic: bool) -> Result<()> {
        if c.action == "stop" {
            return self.stop_by_user();
        }
        if c.action == "retry" {
            let retry = c.retry.context(tr!(invalid_request))?;
            return self.set_continuity(retry, self.continuity().on_launch);
        }
        let mut i = self.inner.lock();
        match c.action.as_str() {
            "linkEffect" => {
                let effect = c.link_effect.context(tr!(invalid_request))?;
                let previous = i.link_effect();
                if effect != i.cfg.link_effect {
                    let mut cfg = i.cfg.clone();
                    cfg.link_effect = effect;
                    self.commit(&mut i, cfg)?;
                }
                i.comparison = None;
                if effect != previous {
                    i.refresh_activity();
                }
            }
            "language" => {
                let choice = c.language.context(tr!(invalid_request))?;
                crate::i18n::save(self.path.parent().context(tr!(missing_settings))?, choice)
                    .context(tr!(save_device_error))?;
            }
            "clear" => {
                if let Some(run) = &i.run {
                    run.live.router.lock().dismiss_key_notice();
                    #[cfg(windows)]
                    run.live.router.lock().dismiss_recovery();
                }
                i.problem.clear();
            }
            "refresh" => {
                if !cfg!(test) {
                    i.addresses = interfaces()
                }
            }
            "rename" | "forgetHost" => {
                ensure!(i.run.is_none(), tr!(stop_first));
                let mut cfg = i.cfg.clone();
                if c.action == "rename" {
                    ensure!(valid_name(&c.name), tr!(invalid_name));
                    cfg.name = c.name.trim().into();
                } else {
                    if let Some(id) = cfg.hosts.remove(&c.addr) {
                        cfg.continuity.views.remove(&id);
                    }
                    cfg.prune_signatures();
                }
                self.commit(&mut i, cfg)?;
                i.local.name = i.cfg.name.clone();
            }
            "disconnect" => {
                let r = i
                    .run
                    .as_ref()
                    .filter(|r| r.live.host && r.ready)
                    .context(tr!(start_first))?;
                let mut router = r.live.router.lock();
                ensure!(router.online(&c.id), tr!(not_online));
                router.finish_peer(&c.id);
            }
            "pauseInput" | "resumeInput" => {
                ensure!(
                    i.run.as_ref().is_none_or(|r| r.live.host),
                    tr!(layout_locked)
                );
                ensure!(
                    i.cfg.peers.iter().any(|p| p.id == c.id),
                    tr!(device_missing)
                );
                let mut cfg = i.cfg.clone();
                if c.action == "pauseInput" {
                    cfg.paused.insert(c.id);
                } else {
                    cfg.paused.remove(&c.id);
                }
                self.commit(&mut i, cfg)?;
                if let Some(r) = &i.run {
                    r.live
                        .router
                        .lock()
                        .layout(i.cfg.positions.clone(), i.cfg.paused.clone());
                }
            }
            "layout" | "nudge" | "resetLayout" | "undoLayout" | "redoLayout" | "forget" => {
                ensure!(
                    i.run
                        .as_ref()
                        .is_none_or(|r| r.live.host && r.pending.is_none()),
                    tr!(layout_locked)
                );
                let mut cfg = i.cfg.clone();
                let previous = cfg.positions.clone();
                if matches!(c.action.as_str(), "undoLayout" | "redoLayout") {
                    cfg.positions = i
                        .history
                        .peek(&c.action)
                        .context(tr!(layout_locked))?
                        .clone();
                } else if c.action == "resetLayout" {
                    cfg.positions = layout::aligned(&cfg.peers);
                } else if c.action == "forget" {
                    let idx = cfg
                        .peers
                        .iter()
                        .position(|d| d.id == c.id)
                        .context(tr!(device_missing))?;
                    cfg.peers.remove(idx);
                    cfg.continuity.views.remove(&c.id);
                    cfg.positions.remove(&c.id);
                    cfg.paused.remove(&c.id);
                    cfg.prune_signatures();
                } else {
                    ensure!(cfg.positions.contains_key(&c.id), tr!(device_missing));
                    let point = if let Some(position) = c.position {
                        position
                    } else {
                        ensure!(
                            c.id != LOCAL && SIDES.contains(&c.side.as_str()),
                            tr!(invalid_side)
                        );
                        cfg.positions[LOCAL].step(&c.side)
                    };
                    if c.action == "nudge" {
                        cfg.positions.insert(c.id.clone(), point);
                    } else {
                        cfg.positions = layout::place(&cfg.positions, &c.id, point)
                            .context(tr!(layout_overlap))?;
                    }
                }
                ensure!(
                    layout::valid(&cfg.positions, &cfg.peers),
                    tr!(layout_overlap)
                );
                for d in &mut cfg.peers {
                    d.side = cfg.positions[LOCAL].direction(cfg.positions[&d.id]).into();
                }
                self.commit(&mut i, cfg)?;
                if previous != i.cfg.positions {
                    i.history.record(&c.action, previous);
                }
                let positions = i.cfg.positions.clone();
                let paused = i.cfg.paused.clone();
                if let Some(r) = &mut i.run {
                    r.invite = None;
                    let mut router = r.live.router.lock();
                    if c.action == "forget" {
                        router.finish_peer(&c.id)
                    }
                    router.layout(positions, paused);
                }
            }
            "host" | "join" | "invite" => {
                if c.action == "invite" {
                    ensure!(SIDES.contains(&c.side.as_str()), tr!(invalid_side));
                    ensure!(
                        i.run
                            .as_ref()
                            .is_none_or(|r| r.live.host && r.pending.is_none()),
                        tr!(pending_request)
                    );
                } else {
                    ensure!(i.run.is_none(), tr!(stop_current))
                }
                if i.run.is_none() {
                    let ip = if c.action == "join" {
                        crate::connect_code::parse(&c.addr).context(tr!(bad_code))?
                    } else {
                        c.addr
                            .parse::<Ipv4Addr>()
                            .ok()
                            .filter(|ip| lan(*ip))
                            .context(tr!(enter_ipv4))?
                    };
                    let mut desk = (self.open)()?;
                    let host = c.action != "join";
                    if !host {
                        desk.prepare_receiver()?
                    }
                    let geometry = desk.refresh()?;
                    (i.local.w, i.local.h) = geometry.size();
                    ensure!(i.local.valid(), tr!(display_size));
                    let live = Arc::new(Live {
                        host,
                        ip,
                        me: i.local.clone(),
                        router: Arc::new(Mutex::new(Router::new(i.local.clone()))),
                        received: Mutex::new(None),
                        stopped: AtomicBool::new(false),
                        streams: Mutex::new(Vec::new()),
                    });
                    live.router.lock().set_local_geometry(geometry);
                    live.router.lock().follow(i.cfg.follow);
                    i.problem.clear();
                    i.recent_host = None;
                    i.run = Some(Run {
                        live: live.clone(),
                        connections: BTreeMap::new(),
                        ready: false,
                        reconnecting: automatic && !host,
                        host_paused: false,
                        controller: None,
                        invite: None,
                        pending: None,
                    });
                    let app = self.clone();
                    thread::spawn(move || app.start(live, desk));
                }
                if c.action == "invite" {
                    i.run.as_mut().unwrap().invite =
                        Some((c.side, Instant::now() + Duration::from_secs(90)))
                }
            }
            "cancelInvite" => {
                if let Some(r) = &mut i.run {
                    r.invite = None;
                    if let Some(p) = &r.pending {
                        p.answer.store(link::NO, Ordering::Release)
                    }
                }
            }
            "approve" | "reject" => {
                let p = i
                    .run
                    .as_ref()
                    .and_then(|r| r.pending.as_ref())
                    .filter(|p| p.code == c.code)
                    .context(tr!(pair_expired))?;
                let value = if c.action == "approve" {
                    link::YES
                } else {
                    link::NO
                };
                ensure!(
                    p.answer
                        .compare_exchange(link::WAIT, value, Ordering::AcqRel, Ordering::Acquire)
                        .is_ok(),
                    tr!(request_handled)
                );
            }
            "mode" => {
                let policy = c.mode.context(tr!(pick_follow))?;
                let mut cfg = i.cfg.clone();
                cfg.follow = policy;
                self.commit(&mut i, cfg)?;
                if let Some(r) = &i.run
                    && r.live.host
                {
                    r.live.router.lock().follow(policy);
                }
            }
            "home" | "split" | "target" => {
                let r = i
                    .run
                    .as_ref()
                    .filter(|r| r.live.host && r.ready)
                    .context(tr!(start_first))?;
                let mut router = r.live.router.lock();
                #[cfg(windows)]
                if router.relay_action(&c.action, &c.which, &c.id, c.split)? {
                    return Ok(());
                }
                match c.action.as_str() {
                    "home" => router.home(),
                    "split" => router.split(c.split),
                    _ => router.target(&c.which, &c.id)?,
                }
            }
            _ => bail!(tr!(unknown_action)),
        }
        Ok(())
    }

    fn start(self: Arc<Self>, live: Arc<Live>, mut desk: Box<dyn Desktop>) {
        let result = if live.host {
            self.host(&live, desk.as_mut())
        } else {
            self.receive_with_retry(&live, desk.as_mut())
        };
        let mut i = self.inner.lock();
        if let Err(e) = result
            && !live.stopped()
        {
            i.problem = e.to_string()
        }
        live.stop();
        i.run = None;
        self.finished.notify_all();
    }

    fn host(&self, l: &Live, d: &mut dyn Desktop) -> Result<()> {
        let listener = TcpListener::bind((l.ip, PORT)).context(tr!(port_busy))?;
        listener.set_nonblocking(true)?;
        let ready = AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                while !l.stopped() {
                    if !ready.load(Ordering::Acquire) {
                        thread::sleep(Duration::from_millis(20));
                        continue;
                    }
                    match listener.accept() {
                        Ok((stream, SocketAddr::V4(peer))) if lan(*peer.ip()) => {
                            if let Ok(socket) = l.track(stream) {
                                scope.spawn(move || {
                                    let _ = self.serve_peer(l, socket);
                                });
                            }
                        }
                        Err(ref e) if e.kind() == ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(30))
                        }
                        Err(_) => thread::sleep(Duration::from_millis(100)),
                        _ => {}
                    }
                }
            });
            let result = d.capture(l.router.clone(), &l.stopped, &|| {
                self.inner.lock().run.as_mut().unwrap().ready = true;
                ready.store(true, Ordering::Release);
            });
            if let Err(e) = &result {
                self.inner.lock().problem = e.to_string()
            }
            l.stop();
            result
        })
    }

    fn serve_peer(&self, l: &Live, socket: Arc<TcpStream>) -> Result<()> {
        let key = self.inner.lock().cfg.identity.clone();
        let mut s = Session::hello(socket, &key, true)?;
        let out = self.authorize(l, &mut s)?;
        let view = self.open_view(l, &s, &out);
        let result = s.run(&out, view.as_deref(), None, |_| bail!(tr!(reverse_input)));
        self.previews.disconnect(view);
        l.router.lock().disconnected(&s.peer.id, &out);
        result.map(|_| ())
    }

    fn receive(&self, l: &Live, d: &mut dyn Desktop) -> Result<SessionEnd> {
        let map = d.refresh()?;
        l.router.lock().set_local_geometry(map.clone());
        let mut local = l.me.clone();
        (local.w, local.h) = map.size();
        let stream =
            TcpStream::connect_timeout(&SocketAddr::from((l.ip, PORT)), Duration::from_secs(4))
                .map_err(|e| {
                    let hint = connection_problem(e.kind(), &l.me.os);
                    anyhow::Error::new(e).context(hint)
                })?;
        let key = self.inner.lock().cfg.identity.clone();
        let mut s = Session::hello(l.track(stream)?, &key, false).context(tr!(verify_failed))?;
        let out = self.authorize(l, &mut s)?;
        let mut receiver = Receiver::new(d, &local, map);
        let view = self.open_view(l, &s, &out);
        let result = s.run(&out, view.as_deref(), Some(&l.received), |e| {
            ensure!(!l.stopped(), tr!(disconnected));
            if self.previews.confirming.load(Ordering::Acquire) {
                return receiver.release_held();
            }
            receiver.apply_live(e, &l.router, &out, s.maps_displays())?;
            if matches!(e, crate::router::Event::Key(..))
                && self.measure_link.load(Ordering::Relaxed)
            {
                out.key_applied();
            }
            Ok(())
        });
        self.previews.disconnect(view);
        result.context(tr!(input_released))
    }

    fn authorize(&self, l: &Live, s: &mut Session) -> Result<Arc<Outbox>> {
        let i = self.inner.lock();
        let id = &s.peer.id;
        let known = if l.host {
            ensure!(!l.router.lock().online(id), tr!(already_online));
            let known = i.cfg.peers.iter().any(|p| p.id == *id);
            let invitation = i.run.as_ref().and_then(|r| r.invite.as_ref());
            if !known && invitation.is_none_or(|(_, t)| *t <= Instant::now()) {
                // A forgotten receiver must leave its wait state instead of
                // treating the host's refusal as an intermittent outage.
                drop(i);
                let _ = s.decline();
                bail!(tr!(no_invite));
            }
            known
        } else if let Some(pin) = i.cfg.hosts.get(&l.ip.to_string()) {
            ensure!(pin == id, tr!(host_changed));
            true
        } else {
            false
        };
        // A saved position by itself is not a trusted ML-DSA identity.
        let signed = i.cfg.matches_signature(id, &s.signature_pin)?;
        let reconnecting = i.run.as_ref().is_some_and(|r| r.reconnecting);
        ensure!(!reconnecting || (known && signed), tr!(verify_again));
        if known && signed && l.me.view_invites {
            s.resume_view = continuity::allowed(&i.cfg, id, &s.signature_pin);
        }
        drop(i);
        let mut me = l.me.clone();
        (me.w, me.h) = l.router.lock().geometry().size();
        let trusted = s
            .introduce(
                &me,
                known && signed,
                self.measure_link.load(Ordering::Relaxed),
                reconnecting,
            )
            .context(tr!(invite_missing))?;
        ensure!(!reconnecting || trusted, tr!(verify_again));
        let answer = Arc::new(AtomicU8::new(if trusted { link::YES } else { link::WAIT }));
        if !trusted {
            let mut i = self.inner.lock();
            let r = i.run.as_mut().unwrap();
            ensure!(r.pending.is_none(), tr!(pending_request));
            if l.host && !known {
                let (side, _) = r
                    .invite
                    .take()
                    .filter(|(_, until)| *until > Instant::now())
                    .context(tr!(no_invite))?;
                s.peer.side = side;
            }
            r.pending = Some(Pair {
                upgrading: known && !signed,
                device: s.peer.clone(),
                code: s.code.clone(),
                answer: answer.clone(),
            });
        }
        let confirmed = s
            .confirm(&answer, &l.stopped)
            .and_then(|()| s.bind_displays(&l.router));
        let mut i = self.inner.lock();
        if !trusted {
            i.run.as_mut().unwrap().pending = None
        }
        let geometry = confirmed?;
        let id = &s.peer.id;
        ensure!(
            !l.stopped() && answer.load(Ordering::Acquire) == link::YES,
            tr!(pair_cancelled)
        );
        let out = Arc::new(Outbox::new(l.host && s.sync_board));
        let mut cfg = i.cfg.clone();
        // Check again after confirmation, under the same lock as persistence.
        let pinned = cfg.matches_signature(id, &s.signature_pin)?;
        ensure!(!trusted || pinned, tr!(verify_again));
        if !trusted {
            cfg.continuity.views.remove(id);
        }
        cfg.signatures.insert(id.clone(), s.signature_pin.clone());
        if l.host {
            ensure!(!l.router.lock().online(id), tr!(already_online));
            if known {
                let old = cfg
                    .peers
                    .iter_mut()
                    .find(|d| d.id == *id)
                    .context(tr!(removed))?;
                s.peer.side.clone_from(&old.side);
                *old = s.peer.clone();
                old.online = false;
            } else {
                ensure!(
                    cfg.peers.iter().all(|d| d.id != *id) && SIDES.contains(&s.peer.side.as_str()),
                    tr!(slot_taken)
                );
                let point = layout::vacant(&cfg.positions, &s.peer.side);
                ensure!(point.valid(), tr!(layout_overlap));
                cfg.positions.insert(id.clone(), point);
                let mut p = s.peer.clone();
                p.online = false;
                cfg.peers.push(p);
            }
            if l.me.preview {
                cfg.continuity.last = Some(crate::config::LastConnection::Host(l.ip.to_string()));
            }
            self.commit(&mut i, cfg)?;
            if !known {
                i.history = Default::default();
            }
            let mut router = l.router.lock();
            router.layout(i.cfg.positions.clone(), i.cfg.paused.clone());
            router.connect_display(s.peer.clone(), out.clone(), geometry);
        } else {
            let last = crate::config::LastConnection::Receiver {
                address: l.ip.to_string(),
                id: id.clone(),
            };
            if !trusted || (l.me.preview && cfg.continuity.last.as_ref() != Some(&last)) {
                cfg.hosts.insert(l.ip.to_string(), id.clone());
                if l.me.preview {
                    cfg.continuity.last = Some(last);
                }
                self.commit(&mut i, cfg)?;
            }
            let r = i.run.as_mut().unwrap();
            *l.received.lock() = None;
            r.controller = Some(s.peer.clone());
            r.reconnecting = false;
            r.host_paused = false;
            r.ready = true;
        }
        out.activity.enable(i.link_effect() == LinkEffect::Traffic);
        let connections = &mut i.run.as_mut().unwrap().connections;
        connections.retain(|_, weak| weak.strong_count() != 0);
        connections.insert(id.clone(), Arc::downgrade(&out));
        Ok(out)
    }
}

#[cfg(test)]
pub(crate) mod tests;
