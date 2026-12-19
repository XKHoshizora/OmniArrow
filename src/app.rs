use crate::{
    config::Config,
    link::{self, Session},
    native::{self, Desktop, Receiver},
    router::*,
};
use anyhow::{Context, Result, bail, ensure};
use parking_lot::{Condvar, Mutex};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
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
type Factory = Arc<dyn Fn() -> Result<Box<dyn Desktop>> + Send + Sync>;

fn connection_problem(kind: ErrorKind, os: &str) -> String {
    let hint = match kind {
        ErrorKind::ConnectionRefused => "主机拒绝连接，请确认主机已在所选地址启动共享",
        ErrorKind::PermissionDenied => "系统拒绝了网络访问，请检查本机网络权限",
        ErrorKind::NetworkUnreachable | ErrorKind::HostUnreachable => {
            "主机不可达，请检查局域网地址和设备间的网络隔离"
        }
        ErrorKind::TimedOut => "连接主机超时，请确认主机已启动共享并允许入站连接",
        _ => "无法连接主机，请检查地址、共享状态和防火墙",
    };
    let mut message = format!("{hint}（TCP {PORT}）");
    if os == "macOS" && kind != ErrorKind::ConnectionRefused {
        message.push_str("。如果刚允许了「本地网络」访问，请重试。也可在「系统设置 → 隐私与安全性 → 本地网络」中检查 Omni Arrow");
    }
    message
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Command {
    pub action: String,
    pub addr: String,
    pub name: String,
    pub id: String,
    pub code: String,
    pub side: String,
    pub which: String,
    pub split: bool,
    pub mode: Option<Follow>,
}

#[derive(Clone, serde::Serialize)]
pub struct Pending {
    pub peer: Device,
    pub code: String,
    pub side: String,
    pub approved: bool,
}

#[derive(Clone, serde::Serialize)]
pub struct Snapshot {
    pub local: Device,
    pub devices: Vec<Device>,
    pub addresses: Vec<String>,
    pub hosts: Vec<String>,
    pub role: &'static str,
    pub address: String,
    pub locator: Option<String>,
    pub ready: bool,
    pub focus: Focus,
    pub problem: String,
    pub mode: Follow,
    pub invite: String,
    pub remaining: u64,
    pub pair: Option<Pending>,
    pub controller: Option<Device>,
}

pub struct App {
    pub previews: crate::preview::Hub,
    pub measure_link: AtomicBool,
    path: PathBuf,
    open: Factory,
    inner: Mutex<Inner>,
    finished: Condvar,
}
struct Inner {
    cfg: Config,
    local: Device,
    addresses: Vec<String>,
    problem: String,
    run: Option<Run>,
}
struct Run {
    live: Arc<Live>,
    ready: bool,
    controller: Option<Device>,
    invite: Option<(String, Instant)>,
    pending: Option<Pair>,
}
struct Pair {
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
        ensure!(!self.stopped() && streams.len() < 10, "连接数已满");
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
            path,
            open,
            finished: Condvar::new(),
            inner: Mutex::new(Inner {
                cfg,
                local,
                problem,
                addresses,
                run: None,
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
        json!(self.snapshot())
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
        serde_json::json!({"crossings":crossings,"ready":ready,"inviting":inviting,"pending":pending,"peers":peers})
    }
    pub fn snapshot(&self) -> Snapshot {
        let i = self.inner.lock();
        let mut s = Snapshot {
            local: i.local.clone(),
            devices: i.cfg.peers.clone(),
            addresses: i.addresses.clone(),
            hosts: i.cfg.hosts.keys().cloned().collect(),
            role: "idle",
            address: String::new(),
            locator: None,
            ready: false,
            focus: Focus::default(),
            problem: i.problem.clone(),
            mode: i.cfg.follow,
            invite: String::new(),
            remaining: 0,
            pair: None,
            controller: None,
        };
        if let Some(r) = &i.run {
            s.role = if r.live.host { "host" } else { "receiver" };
            s.address = r.live.ip.to_string();
            s.ready = r.ready;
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
                side: p.device.side.clone(),
                peer: p.device.clone(),
                code: p.code.clone(),
                approved: p.answer.load(Ordering::Acquire) == link::YES,
            });
            let router = r.live.router.lock();
            s.focus = router.focus.clone();
            for d in &mut s.devices {
                d.online = router.online(&d.id)
            }
        }
        s
    }
    fn commit(&self, i: &mut Inner, cfg: Config) -> Result<()> {
        cfg.save(&self.path).context("无法保存设备设置")?;
        i.cfg = cfg;
        Ok(())
    }

    pub fn stop(&self) {
        let mut i = self.inner.lock();
        let Some(live) = i.run.as_ref().map(|run| run.live.clone()) else {
            return;
        };
        live.stop();
        while i.run.as_ref().is_some_and(|r| Arc::ptr_eq(&live, &r.live)) {
            self.finished.wait(&mut i)
        }
    }

    pub fn command(self: &Arc<Self>, c: Command) -> Result<()> {
        if c.action == "stop" {
            self.stop();
            return Ok(());
        }
        let mut i = self.inner.lock();
        match c.action.as_str() {
            "clear" => i.problem.clear(),
            "refresh" => {
                if !cfg!(test) {
                    i.addresses = interfaces()
                }
            }
            "rename" | "forgetHost" => {
                ensure!(i.run.is_none(), "请先停止共享");
                let mut cfg = i.cfg.clone();
                if c.action == "rename" {
                    ensure!(valid_name(&c.name), "设备名应为 1 至 32 个字符");
                    cfg.name = c.name.trim().into();
                } else {
                    cfg.hosts.remove(&c.addr);
                }
                self.commit(&mut i, cfg)?;
                i.local.name = i.cfg.name.clone();
            }
            "layout" | "forget" => {
                ensure!(
                    i.run
                        .as_ref()
                        .is_none_or(|r| r.live.host && r.pending.is_none()),
                    "当前无法调整布局"
                );
                let mut cfg = i.cfg.clone();
                let idx = cfg
                    .peers
                    .iter()
                    .position(|d| d.id == c.id)
                    .context("设备不存在")?;
                if c.action == "forget" {
                    cfg.peers.remove(idx);
                } else {
                    ensure!(SIDES.contains(&c.side.as_str()), "请选择有效的方位");
                    if let Some(other) = cfg.peers.iter().position(|d| d.side == c.side) {
                        cfg.peers[other].side = cfg.peers[idx].side.clone();
                    }
                    cfg.peers[idx].side = c.side;
                }
                self.commit(&mut i, cfg)?;
                let layout = i.cfg.peers.clone();
                if let Some(r) = &mut i.run {
                    r.invite = None;
                    let mut router = r.live.router.lock();
                    if c.action == "forget" {
                        router.disconnect(&c.id)
                    }
                    router.layout(&layout);
                }
            }
            "host" | "join" | "invite" => {
                if c.action == "invite" {
                    ensure!(
                        SIDES.contains(&c.side.as_str())
                            && i.cfg.peers.iter().all(|p| p.side != c.side),
                        "请选择一个空位"
                    );
                    ensure!(
                        i.run
                            .as_ref()
                            .is_none_or(|r| r.live.host && r.pending.is_none()),
                        "已有连接请求"
                    );
                } else {
                    ensure!(i.run.is_none(), "请先停止当前共享")
                }
                if i.run.is_none() {
                    let ip = if c.action == "join" {
                        crate::connect_code::parse(&c.addr)
                            .context("连接码有误，请核对六位字符，或输入主机的局域网 IPv4 地址")?
                    } else {
                        c.addr
                            .parse::<Ipv4Addr>()
                            .ok()
                            .filter(|ip| lan(*ip))
                            .context("请输入局域网 IPv4 地址")?
                    };
                    let mut desk = (self.open)()?;
                    let host = c.action != "join";
                    if !host {
                        desk.prepare_receiver()?
                    }
                    (i.local.w, i.local.h) = desk.size();
                    ensure!(i.local.valid(), "当前桌面尺寸不受支持");
                    let live = Arc::new(Live {
                        host,
                        ip,
                        me: i.local.clone(),
                        router: Arc::new(Mutex::new(Router::new(i.local.clone()))),
                        stopped: AtomicBool::new(false),
                        streams: Mutex::new(Vec::new()),
                    });
                    live.router.lock().follow(i.cfg.follow);
                    i.problem.clear();
                    i.run = Some(Run {
                        live: live.clone(),
                        ready: false,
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
                    .context("配对请求已失效")?;
                let value = if c.action == "approve" {
                    link::YES
                } else {
                    link::NO
                };
                ensure!(
                    p.answer
                        .compare_exchange(link::WAIT, value, Ordering::AcqRel, Ordering::Acquire)
                        .is_ok(),
                    "请求已处理"
                );
            }
            "mode" => {
                let policy = c.mode.context("请选择键盘跟随方式")?;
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
                    .context("请先启动共享")?;
                let mut router = r.live.router.lock();
                match c.action.as_str() {
                    "home" => router.home(),
                    "split" => router.split(c.split),
                    _ => router.target(&c.which, &c.id)?,
                }
            }
            _ => bail!("未知操作"),
        }
        Ok(())
    }

    fn start(self: Arc<Self>, live: Arc<Live>, mut desk: Box<dyn Desktop>) {
        let result = if live.host {
            self.host(&live, desk.as_mut())
        } else {
            self.receive(&live, desk.as_mut())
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
        let listener = TcpListener::bind((l.ip, PORT))
            .context("无法监听本机地址，请检查端口 44171 是否被占用")?;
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
        let key = self.inner.lock().cfg.key;
        let mut s = Session::hello(socket, &key, true)?;
        let out = self.authorize(l, &mut s)?;
        let view = self.previews.connect(&s.peer, &out, l.me.preview);
        let result = s.run(&out, view.as_deref(), |_| bail!("主机拒绝反向输入"));
        self.previews.disconnect(view);
        l.router.lock().disconnect(&s.peer.id);
        result
    }

    fn receive(&self, l: &Live, d: &mut dyn Desktop) -> Result<()> {
        let stream =
            TcpStream::connect_timeout(&SocketAddr::from((l.ip, PORT)), Duration::from_secs(4))
                .map_err(|e| {
                    let hint = connection_problem(e.kind(), &l.me.os);
                    anyhow::Error::new(e).context(hint)
                })?;
        let key = self.inner.lock().cfg.key;
        let mut s = Session::hello(l.track(stream)?, &key, false).context(
            "无法建立混合加密连接。请将两台电脑都更新至 Omni Arrow 0.5.0 或更高版本后重试。",
        )?;
        let out = self.authorize(l, &mut s)?;
        let mut receiver = Receiver::new(d, &l.me);
        let view = self.previews.connect(&s.peer, &out, l.me.preview);
        let result = s.run(&out, view.as_deref(), |e| {
            ensure!(!l.stopped(), "已断开");
            if self.previews.confirming.load(Ordering::Acquire) {
                return receiver.release_held();
            }
            receiver.apply(e)
        });
        self.previews.disconnect(view);
        result.context("连接已断开，键鼠已释放")
    }

    fn authorize(&self, l: &Live, s: &mut Session) -> Result<Arc<Outbox>> {
        let i = self.inner.lock();
        let id = &s.peer.id;
        let known = if l.host {
            ensure!(!l.router.lock().online(id), "设备已连接");
            let known = i.cfg.peers.iter().any(|p| p.id == *id);
            let invitation = i.run.as_ref().and_then(|r| r.invite.as_ref());
            ensure!(
                known || invitation.is_some_and(|(_, t)| *t > Instant::now()),
                "没有有效邀请"
            );
            known
        } else if let Some(pin) = i.cfg.hosts.get(&l.ip.to_string()) {
            ensure!(
                pin == id,
                "主机身份已更改，已阻止连接。请先核实设备，再移除旧记录"
            );
            true
        } else {
            false
        };
        drop(i);
        let trusted = s
            .introduce(&l.me, known, self.measure_link.load(Ordering::Relaxed))
            .context("对方未接受连接，请检查主机是否已创建邀请")?;
        let id = &s.peer.id;
        let answer = Arc::new(AtomicU8::new(if trusted { link::YES } else { link::WAIT }));
        if !trusted {
            let mut i = self.inner.lock();
            let r = i.run.as_mut().unwrap();
            ensure!(r.pending.is_none(), "已有连接请求");
            if l.host && !known {
                let (side, _) = r
                    .invite
                    .take()
                    .filter(|(_, until)| *until > Instant::now())
                    .context("没有有效邀请")?;
                s.peer.side = side;
            }
            r.pending = Some(Pair {
                device: s.peer.clone(),
                code: s.code.clone(),
                answer: answer.clone(),
            });
        }
        let confirmed = s.confirm(&answer, &l.stopped);
        let mut i = self.inner.lock();
        if !trusted {
            i.run.as_mut().unwrap().pending = None
        }
        confirmed?;
        ensure!(
            !l.stopped() && answer.load(Ordering::Acquire) == link::YES,
            "配对已取消"
        );
        let out = Arc::new(Outbox::default());
        let mut cfg = i.cfg.clone();
        if l.host {
            ensure!(!l.router.lock().online(id), "设备已连接");
            if known {
                let old = cfg
                    .peers
                    .iter_mut()
                    .find(|d| d.id == *id)
                    .context("设备已被移除")?;
                s.peer.side.clone_from(&old.side);
                *old = s.peer.clone();
                old.online = false;
            } else {
                ensure!(
                    cfg.peers
                        .iter()
                        .all(|d| d.side != s.peer.side && d.id != *id),
                    "位置已被占用"
                );
                let mut p = s.peer.clone();
                p.online = false;
                cfg.peers.push(p);
            }
            self.commit(&mut i, cfg)?;
            l.router.lock().connect(s.peer.clone(), out.clone());
        } else {
            if !known {
                cfg.hosts.insert(l.ip.to_string(), id.clone());
                self.commit(&mut i, cfg)?;
            }
            let r = i.run.as_mut().unwrap();
            r.controller = Some(s.peer.clone());
            r.ready = true;
        }
        Ok(out)
    }
}

#[cfg(test)]
pub(crate) mod tests;
