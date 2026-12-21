//! Session-scoped thumbnails. A fresh mutual grant can resume only after a
//! matching, authenticated opt-in. A remote request alone never grants access.
use crate::router::{Device, Outbox};
use anyhow::{Result, ensure};
use parking_lot::Mutex;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

#[cfg(any(target_os = "macos", test))]
mod dynamic_wallpaper;
#[cfg(any(target_os = "macos", all(unix, test)))]
mod wall_access;
#[cfg(target_os = "macos")]
pub(crate) use platform::{
    cancel_wallpaper_request, request_wallpaper, selected_cover, wall_can_prompt, wall_stage,
};
#[cfg(target_os = "macos")]
pub(crate) use wall_access::Stage;
mod invites;
pub use invites::{Exchange, Invite};
#[cfg(target_os = "linux")]
#[path = "preview/linux.rs"]
mod platform;
#[cfg(windows)]
#[path = "preview/windows.rs"]
mod platform;
#[cfg(target_os = "macos")]
#[path = "preview/macos.rs"]
mod platform;
#[cfg(test)]
mod tests;

pub const W: usize = 192;
pub const H: usize = 108;
const BYTES: usize = W * H * 2;
const CHUNK: usize = 1920;
const LEASE: Duration = Duration::from_millis(2800);
const SECOND: Duration = Duration::from_secs(1);
const ACK: u8 = 0;
const PAUSE: u8 = 3;
const UNAVAILABLE: u8 = 4;
const UNCHANGED: u8 = 5;

/// Only count a completed thumbnail after its final chunk has been written.
/// ACKs, invitations, unchanged wallpaper and diagnostic probes share the
/// queue, but none of them carry pixels.
pub(crate) fn frame_tail(bytes: &[u8]) -> bool {
    let [0, _, _, kind, index, pixels @ ..] = bytes else {
        return false;
    };
    (*kind == Mode::Wallpaper as u8 || *kind == Mode::Live as u8)
        && usize::from(*index) == (BYTES - 1) / CHUNK
        && pixels.len() == (BYTES - 1) % CHUNK + 1
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum Mode {
    #[default]
    Static,
    Wallpaper,
    Live,
}
impl Mode {
    fn parse(v: u8) -> Result<Self> {
        match v {
            0 => Ok(Self::Static),
            1 => Ok(Self::Wallpaper),
            2 => Ok(Self::Live),
            _ => anyhow::bail!("invalid preview mode"),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Static => tr!(default_image),
            Self::Wallpaper => tr!(wallpaper),
            Self::Live => tr!(screen),
        }
    }
}

pub struct Frame(pub Vec<u8>);
impl Frame {
    pub fn rgb(&self) -> Vec<u8> {
        self.0
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|v| {
                let bits = u16::from_le_bytes([v[0], v[1]]);
                [
                    ((bits >> 11) * 255 / 31) as u8,
                    (((bits >> 5) & 63) * 255 / 63) as u8,
                    ((bits & 31) * 255 / 31) as u8,
                ]
            })
            .collect()
    }
}

fn pack(mut pixel: impl FnMut(usize, usize) -> [u8; 3]) -> Frame {
    let mut data = Vec::with_capacity(BYTES);
    for y in 0..H {
        for x in 0..W {
            let [r, g, b] = pixel(x, y).map(u16::from);
            data.extend_from_slice(&((r >> 3) << 11 | (g >> 2) << 5 | b >> 3).to_le_bytes());
        }
    }
    Frame(data)
}

#[cfg(not(target_os = "macos"))]
fn wallpaper(path: &std::path::Path) -> Option<Frame> {
    use image::{ImageReader, Limits};
    if !path.is_absolute() {
        return None;
    }
    #[cfg(windows)]
    if !matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
    {
        return None;
    }
    let meta = path.metadata().ok()?;
    if !meta.is_file() || meta.len() > 40 * 1024 * 1024 {
        return None;
    }
    let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(12288);
    limits.max_image_height = Some(12288);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let img = reader
        .decode()
        .ok()?
        .thumbnail_exact(W as u32, H as u32)
        .into_rgb8();
    Some(pack(|x, y| img.get_pixel(x as u32, y as u32).0))
}

#[derive(Default)]
pub struct Hub {
    peers: Mutex<BTreeMap<String, Arc<Peer>>>,
    pub confirming: AtomicBool,
}
impl Hub {
    pub fn local(&self, d: Device) {
        let local = Arc::new(Peer {
            device: d.clone(),
            session: 0,
            out: Weak::new(),
            state: Mutex::default(),
        });
        self.peers.lock().insert(d.id, local);
    }
    pub fn connect(&self, d: &Device, out: &Arc<Outbox>, enabled: bool) -> Option<Arc<Peer>> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        if !enabled || !d.preview {
            return None;
        }
        let peer = Arc::new(Peer {
            device: d.clone(),
            session: NEXT.fetch_add(1, Ordering::Relaxed),
            out: Arc::downgrade(out),
            state: Mutex::default(),
        });
        self.peers.lock().insert(d.id.clone(), peer.clone());
        Some(peer)
    }
    pub fn disconnect(&self, peer: Option<Arc<Peer>>) {
        if let Some(peer) = peer {
            let mut peers = self.peers.lock();
            if peers
                .get(&peer.device.id)
                .is_some_and(|v| v.session == peer.session)
            {
                peers.remove(&peer.device.id);
            }
            *peer.state.lock() = State {
                closed: true,
                ..Default::default()
            };
        }
    }
    pub fn all(&self) -> Vec<Arc<Peer>> {
        self.peers.lock().values().cloned().collect()
    }
    pub fn drawn(&self, id: &str, frame: &Arc<Frame>) {
        if let Some(peer) = self.peers.lock().get(id) {
            let mut s = peer.state.lock();
            if s.last_drawn != s.rx && s.received.as_ref().is_some_and(|f| Arc::ptr_eq(f, frame)) {
                s.last_drawn = s.rx;
                s.drawn += 1;
            }
        }
    }
    pub fn sharing(&self) -> bool {
        self.all()
            .iter()
            .any(|p| p.session != 0 && p.info().grant != Mode::Static)
    }
}

pub struct Peer {
    pub device: Device,
    pub session: u64,
    out: Weak<Outbox>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    // Only a downscaled image, scoped to this particular wallpaper grant.
    // Never put the chosen file, path or pixels in preferences or the hub.
    cover: Option<Arc<Frame>>,
    exchange: Exchange,
    deadline: Option<std::time::Instant>,
    message: Option<&'static str>,
    sent_preview: Option<Arc<Frame>>,
    rx: u64,
    tx: u64,
    drawn: u64,
    last_drawn: u64,
    rtt_us: Vec<u64>,
    handshake_us: Option<u64>,
    kx: Option<&'static str>,
    suite: Option<&'static str>,
    capture_ms: u64,
    closed: bool,
    selected: Mode,
    demand: Mode,
    grant: Mode,
    requested: Mode,
    offered: Mode,
    last_request: Option<Duration>,
    last_heartbeat: Option<Duration>,
    last_frame: Option<Duration>,
    received: Option<Arc<Frame>>,
    assembly: Vec<u8>,
    issue: u8,
    local_issue: u8,
    generation: u64,
    worker: u64,
    sent: Option<Duration>,
    checked: Option<Duration>,
}

// Use one clock for the viewer, the capture worker and the sender. Wall-clock
// corrections must not expire a live view, but sleep must expire stale frames.
#[cfg(unix)]
fn uptime() -> Duration {
    use rustix::time::{ClockId, clock_gettime};
    #[cfg(target_os = "linux")]
    let clock = ClockId::Boottime;
    // On macOS CLOCK_MONOTONIC includes sleep, unlike CLOCK_UPTIME_RAW.
    #[cfg(not(target_os = "linux"))]
    let clock = ClockId::Monotonic;
    let t = clock_gettime(clock);
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}
#[cfg(windows)]
fn uptime() -> Duration {
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    // SAFETY: GetTickCount64 takes no arguments and has no preconditions.
    Duration::from_millis(unsafe { GetTickCount64() })
}
fn recent(t: Option<Duration>, max: Duration) -> bool {
    t.and_then(|t| uptime().checked_sub(t))
        .is_some_and(|age| age < max)
}
impl State {
    fn clear(&mut self) {
        self.received = None;
        self.last_frame = None;
        self.assembly.clear();
        self.issue = ACK;
    }
    fn wanted(&self) -> bool {
        !self.closed
            && !self.exchange.pending()
            && self.grant != Mode::Static
            && self.grant == self.requested
            && recent(self.last_request, LEASE)
    }
    fn status(&self) -> &'static str {
        if self.demand == Mode::Static {
            tr!(builtin_hint)
        } else if self.offered != self.demand {
            tr!(preparing)
        } else if self.issue == PAUSE {
            tr!(remote_locked)
        } else if self.issue == UNAVAILABLE && self.demand == Mode::Wallpaper {
            tr!(no_wallpaper)
        } else if self.issue == UNAVAILABLE {
            tr!(remote_permission)
        } else if self.received.is_none() {
            tr!(fallback_art)
        } else if self.demand == Mode::Wallpaper {
            tr!(still_hint)
        } else {
            tr!(live_hint)
        }
    }
    fn placeholder(&self) -> Option<&'static str> {
        if self.selected == Mode::Static || self.received.is_some() {
            return None;
        }
        Some(if self.demand == Mode::Static || self.issue == PAUSE {
            tr!(paused)
        } else if self.offered != self.selected {
            tr!(pending)
        } else if self.issue == UNAVAILABLE {
            if self.selected == Mode::Wallpaper {
                tr!(no_cover)
            } else {
                tr!(no_image)
            }
        } else {
            tr!(loading)
        })
    }
}

pub struct Info {
    pub exchange: Exchange,
    pub problem: Option<&'static str>,
    #[cfg(target_os = "macos")]
    pub permission: Option<Mode>,
    pub selected: Mode,
    pub grant: Mode,
    pub requested: Mode,
    pub placeholder: Option<&'static str>,
    pub status: &'static str,
    pub sending: &'static str,
}

impl Peer {
    pub(crate) fn record_handshake(
        &self,
        elapsed: Duration,
        group: &'static str,
        suite: &'static str,
    ) {
        let mut s = self.state.lock();
        s.handshake_us = Some(elapsed.as_micros() as u64);
        s.kx = Some(group);
        s.suite = Some(suite);
    }

    pub(crate) fn record_rtt(&self, elapsed: Duration) {
        let mut s = self.state.lock();
        if !s.closed && s.rtt_us.len() < 32 {
            s.rtt_us.push(elapsed.as_micros() as u64);
        }
    }
    pub fn counts(&self) -> serde_json::Value {
        let keyboard = self.out.upgrade().map(|q| q.keyboard_stats());
        let i = self.info();
        let mut s = self.state.lock();
        let samples = std::mem::take(&mut s.rtt_us);
        serde_json::json!({
            "rx":s.rx, "tx":s.tx, "drawn":s.drawn, "rtt_us":samples, "capture_ms":s.capture_ms,
            "handshake_us":s.handshake_us, "kx":s.kx, "suite":s.suite,
            "device_signature":s.handshake_us.map(|_| "ML-DSA-65"),
            "selected":s.selected as u8, "requested":i.requested as u8, "grant":s.grant as u8,
            "status":i.status, "sending":i.sending, "keyboard":keyboard
        })
    }
    pub fn take_message(&self) -> Option<&'static str> {
        self.state.lock().message.take()
    }
    pub fn info(&self) -> Info {
        let mut s = self.state.lock();
        self.expire(&mut s);
        let sending = if !s.wanted() {
            tr!(wait_viewer)
        } else if s.local_issue == PAUSE {
            tr!(lock_unknown)
        } else if s.local_issue == UNAVAILABLE && s.grant == Mode::Wallpaper {
            tr!(no_local_wall)
        } else if s.local_issue == UNAVAILABLE {
            tr!(capture_denied)
        } else {
            tr!(sending)
        };
        #[cfg(windows)]
        let sending = if s.grant == Mode::Wallpaper
            && s.wanted()
            && matches!(s.local_issue, UNCHANGED | 1)
            && platform::using_cover()
        {
            tr!(engine)
        } else {
            sending
        };
        #[cfg(target_os = "macos")]
        let sending = if s.cover.is_some() && s.wanted() && matches!(s.local_issue, UNCHANGED | 1) {
            tr!(cover_in_use)
        } else if s.grant == Mode::Wallpaper
            && s.wanted()
            && matches!(s.local_issue, UNCHANGED | 1)
            && platform::using_cover()
        {
            tr!(dynamic)
        } else {
            sending
        };
        let problem = if s.wanted() && s.local_issue == UNAVAILABLE {
            Some(if s.grant == Mode::Wallpaper {
                tr!(local_cover_missing)
            } else {
                tr!(check_capture)
            })
        } else if s.issue == UNAVAILABLE {
            Some(if s.selected == Mode::Wallpaper {
                tr!(remote_cover_missing)
            } else {
                tr!(remote_screen_missing)
            })
        } else if s.wanted() && s.local_issue == PAUSE {
            Some(tr!(preview_local_paused))
        } else if s.issue == PAUSE {
            Some(tr!(preview_remote_paused))
        } else {
            None
        };
        #[cfg(target_os = "macos")]
        let permission = if s.wanted() && s.local_issue == UNAVAILABLE {
            match s.grant {
                Mode::Wallpaper if s.cover.is_none() => Some(s.grant),
                Mode::Live if !platform::recording_allowed() => Some(s.grant),
                _ => None,
            }
        } else {
            None
        };
        #[cfg(target_os = "macos")]
        let problem = match permission {
            Some(Mode::Wallpaper)
                if matches!(wall_stage(), Some(Stage::Explain | Stage::Denied)) =>
            {
                Some(tr!(permit_wall_hint))
            }
            Some(Mode::Live) => Some(tr!(check_capture)),
            _ => problem,
        };
        Info {
            exchange: s.exchange,
            problem,
            #[cfg(target_os = "macos")]
            permission,
            selected: s.selected,
            grant: s.grant,
            requested: if recent(s.last_request, LEASE) {
                s.requested
            } else {
                Mode::Static
            },
            placeholder: s.placeholder(),
            status: if self.session == 0 && s.issue == UNAVAILABLE {
                if s.selected == Mode::Wallpaper {
                    tr!(fallback_cover)
                } else {
                    tr!(recording_failed)
                }
            } else if self.session == 0 && s.issue == PAUSE {
                tr!(unlock_to_view)
            } else if self.session == 0 && s.received.is_none() && s.selected != Mode::Static {
                tr!(loading_local)
            } else {
                s.status()
            },
            sending,
        }
    }
    pub fn select(&self, mode: Mode) {
        let mut s = self.state.lock();
        s.selected = mode;
        self.watch(&mut s, mode);
    }
    fn watch(&self, s: &mut State, mode: Mode) {
        if s.closed {
            return;
        }
        if s.demand != mode {
            s.demand = mode;
            s.clear();
            // Our display demand is independent of the other computer's.
            // Only reset the outgoing still when the recipient changes
            // its demand, or the current grant or capture state changes.
            self.queue(s, ACK, None);
        } else if mode != Mode::Static && !recent(s.last_heartbeat, SECOND) {
            self.queue(s, ACK, None);
        }
        if !recent(s.last_frame, LEASE) && s.received.is_some() {
            s.clear()
        }
    }
    pub fn visible(&self, show: bool) -> Option<Arc<Frame>> {
        let mut s = self.state.lock();
        let mode = if show { s.selected } else { Mode::Static };
        self.watch(&mut s, mode);
        s.received.clone()
    }

    // Every packet carries current interests. Only the originating device writes
    // grant. Each connection starts empty. Only a separately authenticated
    // match of both devices' saved choices can resume mutual viewing.
    fn queue(&self, s: &mut State, kind: u8, frame: Option<&Frame>) {
        if self.session == 0 {
            // A local-only preview has no network outbox and no remote recipient.
            if kind == ACK {
                if s.requested != s.demand {
                    s.generation += 1;
                    s.checked = None;
                    s.sent = None;
                }
                s.requested = s.demand;
                s.offered = s.grant;
                s.last_heartbeat = Some(uptime());
                s.last_request = s.last_heartbeat;
            } else if matches!(kind, PAUSE | UNAVAILABLE) {
                s.clear();
                s.issue = kind;
            } else {
                if let Some(frame) = frame {
                    s.received = Some(Arc::new(Frame(frame.0.clone())));
                }
                s.last_frame = Some(uptime());
                s.issue = ACK;
            }
            return;
        }
        let Some(out) = self.out.upgrade() else {
            return;
        };
        let mut q = VecDeque::new();
        let header = [0, s.demand as u8, s.grant as u8, kind];
        if let Some(frame) = frame {
            s.tx += 1;
            for (n, data) in frame.0.chunks(CHUNK).enumerate() {
                let mut v = Vec::with_capacity(data.len() + 5);
                v.extend_from_slice(&header);
                v.push(n as u8);
                v.extend_from_slice(data);
                q.push_back(v);
            }
        } else {
            q.push_back(header.to_vec());
        }
        s.last_heartbeat = Some(uptime());
        out.pictures(q, matches!(kind, ACK | UNCHANGED) && s.wanted());
    }
    pub fn receive(&self, data: &[u8]) -> Result<()> {
        ensure!(data.len() >= 4 && data[0] == 0, "invalid preview");
        if data[3] == invites::COMMAND {
            return self.receive_command(data);
        }
        let (want, offer, kind) = (Mode::parse(data[1])?, Mode::parse(data[2])?, data[3]);
        let mut s = self.state.lock();
        if s.closed {
            return Ok(());
        }
        if offer != s.offered {
            s.offered = offer;
            s.clear();
        }
        if s.requested != want || !recent(s.last_request, LEASE) {
            s.requested = want;
            s.sent_preview = None;
            s.generation += 1;
            s.sent = None;
            s.checked = None;
            if s.grant != Mode::Static && s.grant != want {
                self.queue(&mut s, ACK, None);
            }
        }
        s.last_request = Some(uptime());
        if s.demand == Mode::Static || s.demand != s.offered {
            return Ok(());
        }
        if kind == ACK {
            return Ok(());
        }
        if kind == UNCHANGED && s.demand == Mode::Wallpaper {
            if s.received.is_some() {
                s.last_frame = Some(uptime());
            } else if s.issue != UNCHANGED
                && let Some(out) = self.out.upgrade()
            {
                // A fast hide/show can coalesce the viewer's pause with its
                // resume. With no still to renew, send an ordered reset before
                // the current demand. Do this once per miss, even if more
                // unchanged notices are already in flight.
                s.issue = UNCHANGED;
                s.assembly.clear();
                out.view_command(vec![0, Mode::Static as u8, s.grant as u8, ACK]);
                self.queue(&mut s, ACK, None);
            }
            return Ok(());
        }
        if kind == PAUSE || kind == UNAVAILABLE {
            s.clear();
            s.issue = kind;
            return Ok(());
        }
        if kind != s.demand as u8 || data.len() <= 5 {
            return Ok(());
        }
        let offset = data[4] as usize * CHUNK;
        if offset == 0 {
            s.assembly.clear()
        }
        if offset != s.assembly.len() || data.len() - 5 != CHUNK.min(BYTES - offset) {
            s.assembly.clear();
            return Ok(());
        }
        s.assembly.extend_from_slice(&data[5..]);
        if s.assembly.len() == BYTES {
            if let Some(out) = self.out.upgrade() {
                out.activity.received_frame();
            }
            s.rx += 1;
            s.received = Some(Arc::new(Frame(std::mem::take(&mut s.assembly))));
            s.last_frame = Some(uptime());
            s.issue = ACK;
        }
        Ok(())
    }

    /// Return whether the grant changed. Callers revoking a batch can update
    /// just the matching saved choices, without racing a separate info read.
    pub fn allow(self: &Arc<Self>, mode: Mode) -> bool {
        let mut s = self.state.lock();
        let previous = s.grant;
        // The tray's global revoke must also cancel a pending invitation. It
        // cannot leave a matching late acceptance capable of starting a view.
        if self.session != 0 && mode == Mode::Static && self.revoke_invite(&mut s) {
            return true;
        }
        self.permit(&mut s, mode);
        previous != s.grant
    }

    // A file panel can outlive the invitation. Bind the user's confirmation
    // to the exact grant, not just the name of the device or the picture mode.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn cover_scope(&self) -> Option<(u64, bool)> {
        let s = self.state.lock();
        (!s.closed && s.grant == Mode::Wallpaper && !s.exchange.pending())
            .then_some((s.worker, s.cover.is_some()))
    }

    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn set_cover(&self, worker: u64, image: Option<Arc<Frame>>) -> bool {
        let mut s = self.state.lock();
        if s.closed
            || s.worker != worker
            || s.grant != Mode::Wallpaper
            || s.exchange.pending()
            || image.as_ref().is_some_and(|frame| frame.0.len() != BYTES)
        {
            return false;
        }
        s.cover = image;
        s.generation += 1;
        s.sent = None;
        s.checked = None;
        s.sent_preview = None;
        s.local_issue = ACK;
        if self.session == 0 {
            s.clear();
        } else if let Some(out) = self.out.upgrade() {
            // Discard unsent chunks from the previous source, not input.
            out.pictures(VecDeque::new(), false);
        }
        true
    }
    fn permit(self: &Arc<Self>, s: &mut State, mode: Mode) {
        if s.closed || s.grant == mode {
            return;
        }
        s.grant = mode;
        s.cover = None;
        s.sent_preview = None;
        s.generation += 1;
        s.sent = None;
        s.checked = None;
        s.local_issue = ACK;
        self.queue(s, ACK, None);
        if mode == Mode::Static {
            return;
        }
        let weak = Arc::downgrade(self);
        let permission = s.generation;
        s.worker = permission;
        // Unit tests drive step() with synthetic images, never a user's screen.
        if cfg!(test) {
            return;
        }
        std::thread::spawn(move || {
            while let Some(peer) = weak.upgrade() {
                let began = std::time::Instant::now();
                if !peer.step(permission, platform::unlocked, platform::capture) {
                    break;
                }
                drop(peer);
                // Include capture time in the polling period. A 150 ms capture
                // should not turn a 1 s cadence into a 1.15 s cadence.
                if let Some(rest) = Duration::from_millis(200).checked_sub(began.elapsed()) {
                    std::thread::sleep(rest);
                }
            }
        });
    }

    // No GUI or input locks across native capture. Recheck the permission,
    // subscription and screen state after capture and before queueing.
    fn step(
        &self,
        worker: u64,
        unlocked: impl Fn() -> bool,
        capture: impl FnOnce(Mode) -> Option<Frame>,
    ) -> bool {
        let (mode, generation, refresh, cover) = {
            let mut s = self.state.lock();
            self.expire(&mut s);
            if s.closed || worker != s.worker || s.grant == Mode::Static {
                return false;
            }
            if !s.wanted() {
                s.sent = None;
                s.sent_preview = None;
                return true;
            }
            if recent(s.checked, SECOND) {
                return true;
            }
            s.checked = Some(uptime());
            (
                s.grant,
                s.generation,
                s.grant == Mode::Live || !recent(s.sent, Duration::from_secs(30)),
                s.cover.clone(),
            )
        };
        let start = std::time::Instant::now();
        let active = unlocked();
        let frame = if active && refresh {
            if let Some(chosen) = cover {
                Some(Frame(chosen.0.clone()))
            } else {
                capture(mode)
            }
        } else {
            None
        };
        let status = if !active || (refresh && !unlocked()) {
            PAUSE
        } else if !refresh {
            UNCHANGED
        } else if frame.is_none() {
            UNAVAILABLE
        } else {
            mode as u8
        };
        let mut s = self.state.lock();
        if !s.wanted() || s.generation != generation || worker != s.worker {
            return s.worker == worker;
        }
        s.local_issue = status;
        if matches!(status, PAUSE | UNAVAILABLE) {
            s.sent = None;
            s.sent_preview = None;
            self.queue(&mut s, status, None);
        } else {
            if frame.is_some() {
                s.capture_ms = start.elapsed().as_millis() as u64;
                s.sent = Some(uptime())
            }
            self.queue(&mut s, status, frame.as_ref());
            if let Some(frame) = frame
                && matches!(s.exchange, Exchange::Active(invite) if invite.mutual)
            {
                s.sent_preview = Some(Arc::new(frame));
            }
        }
        true
    }
}
