//! Physical focus and geometry. No I/O, OS calls or blocking socket writes here.
use anyhow::{Result, ensure};
use parking_lot::{Condvar, Mutex};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};

pub const LOCAL: &str = "local";
pub const SIDES: [&str; 4] = ["left", "right", "up", "down"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Follow {
    #[default]
    Smart,
    Click,
    Always,
}

// This window is sampled exactly once per crossing. There is no delayed
// transfer: a pause in typing cannot move a subsequent key to another screen.
const TYPING_WINDOW: Duration = Duration::from_millis(900);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Device {
    #[serde(default)]
    pub preview: bool,
    pub view_invites: bool,
    pub id: String,
    pub name: String,
    pub os: String,
    pub w: i32,
    pub h: i32,
    pub side: String,
    #[serde(skip_deserializing)]
    pub online: bool,
}
impl Device {
    pub fn valid(&self) -> bool {
        (64..=32768).contains(&self.w)
            && (64..=32768).contains(&self.h)
            && matches!(self.os.as_str(), "Windows" | "macOS" | "Linux")
            && valid_name(&self.name)
    }
}

pub fn valid_name(s: &str) -> bool {
    !s.trim().is_empty()
        && s.chars().count() <= 32
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Focus {
    pub mouse: String,
    pub keyboard: String,
    pub split: bool,
}
impl Default for Focus {
    fn default() -> Self {
        Self {
            mouse: LOCAL.into(),
            keyboard: LOCAL.into(),
            split: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    Move(i32, i32),
    Button(u16, bool),
    Key(u16, bool),
    Wheel(i32, i32),
    ReleaseMouse,
    ReleaseKeys,
    Ping,
}
impl Event {
    pub fn valid(self, d: &Device) -> bool {
        match self {
            Self::Move(x, y) => (0..d.w).contains(&x) && (0..d.h).contains(&y),
            Self::Button(k, _) => matches!(k, 1..=3),
            Self::Key(k, _) => matches!(k,1..=83|86..=88|96..=111|119|125..=127),
            Self::Wheel(x, y) => x.unsigned_abs() <= 32 && y.unsigned_abs() <= 32,
            _ => true,
        }
    }
}

// Contiguous cursor moves can be merged. Never drop a key transition or move
// it across a click. A stalled peer loses focus before it can block the hook.
#[derive(Default)]
struct Buffer {
    events: VecDeque<Event>,
    pictures: VecDeque<Vec<u8>>,
    view_commands: VecDeque<Vec<u8>>,
    merge_motion: bool,
    closed: bool,
}
#[derive(Default)]
pub struct Outbox {
    buffer: Mutex<Buffer>,
    ready: Condvar,
}
pub enum Packet {
    Input(Event),
    Picture(Vec<u8>),
}
impl Outbox {
    // Requests and replies must not be overwritten by a newer thumbnail.
    // The input queue stays first even while a preview is being negotiated.
    pub fn view_command(&self, bytes: Vec<u8>) {
        let mut b = self.buffer.lock();
        if b.closed {
            return;
        }
        if b.view_commands.len() >= 32 {
            b.closed = true;
            self.ready.notify_all();
            return;
        }
        b.view_commands.push_back(bytes);
        self.ready.notify_one();
    }
    // A single replaceable thumbnail. Input always wins, even mid-picture.
    pub fn pictures(&self, data: VecDeque<Vec<u8>>, keep_frame: bool) {
        let mut b = self.buffer.lock();
        if !b.closed {
            // A heartbeat or local visibility change is independent of the
            // frame going in the other direction. Update its demand byte
            // without dropping the remaining chunks. A revoked grant or
            // stopped viewer always replaces the outstanding frame.
            if keep_frame
                && let (Some(update), Some(first)) = (data.front(), b.pictures.front())
                && first.len() > 5
                && update.len() == 4
                && first[2] == update[2]
            {
                for part in &mut b.pictures {
                    part[1] = update[1];
                }
                return;
            }
            b.pictures = data;
            self.ready.notify_one();
        }
    }
    fn push(&self, e: Event) -> bool {
        self.enqueue(e, false)
    }
    // The receiver must see the seam before later motion, even if the
    // writer was asleep when a high polling rate mouse crossed the edge.
    fn enter(&self, at: Point) -> bool {
        self.enqueue(Event::Move(at.0, at.1), true)
    }
    fn enqueue(&self, e: Event, entry: bool) -> bool {
        let mut b = self.buffer.lock();
        if b.closed {
            return false;
        }
        let motion = !entry && matches!(e, Event::Move(..));
        if motion && b.merge_motion {
            b.events.pop_back();
        }
        if b.events.len() >= 256 {
            b.closed = true;
            self.ready.notify_all();
            return false;
        }
        b.events.push_back(e);
        b.merge_motion = motion;
        self.ready.notify_one();
        true
    }
    pub fn close(&self) {
        let mut b = self.buffer.lock();
        b.closed = true;
        b.events.clear();
        b.pictures.clear();
        b.view_commands.clear();
        self.ready.notify_all();
    }
    #[cfg(test)]
    pub fn next(&self) -> Option<Event> {
        match self.packet()? {
            Packet::Input(event) => Some(event),
            Packet::Picture(_) => panic!("unexpected thumbnail"),
        }
    }
    pub fn packet(&self) -> Option<Packet> {
        let mut b = self.buffer.lock();
        if b.events.is_empty() && b.pictures.is_empty() && b.view_commands.is_empty() && !b.closed {
            self.ready.wait_for(&mut b, Duration::from_millis(700));
        }
        if b.closed {
            None
        } else if let Some(e) = b.events.pop_front() {
            Some(Packet::Input(e))
        } else if let Some(data) = b.view_commands.pop_front() {
            Some(Packet::Picture(data))
        } else {
            Some(
                b.pictures
                    .pop_front()
                    .map(Packet::Picture)
                    .unwrap_or(Packet::Input(Event::Ping)),
            )
        }
    }
}

type Point = (i32, i32);
pub type Shared = Arc<Mutex<Router>>;
pub struct Router {
    local: Device,
    peers: BTreeMap<String, (Device, Arc<Outbox>)>,
    pub focus: Focus,
    pub crossings: u64,
    policy: Follow,
    last_typing: Option<Instant>,
    pos: Point,
    warp: Option<Point>,
    keys: HashMap<u16, String>,
    buttons: HashMap<u16, String>,
}

fn scale(v: i32, from: i32, to: i32) -> i32 {
    (v.clamp(0, from - 1) * (to - 1) + (from - 1) / 2) / (from - 1)
}

impl Router {
    pub fn new(local: Device) -> Self {
        Self {
            local,
            peers: BTreeMap::new(),
            focus: Focus::default(),
            crossings: 0,
            policy: Follow::default(),
            last_typing: None,
            pos: (0, 0),
            warp: None,
            keys: HashMap::new(),
            buttons: HashMap::new(),
        }
    }
    pub fn connect(&mut self, d: Device, out: Arc<Outbox>) {
        self.peers.insert(d.id.clone(), (d, out));
    }
    pub fn online(&self, id: &str) -> bool {
        self.peers.contains_key(id)
    }
    pub fn disconnect(&mut self, id: &str) {
        if self.focus.keyboard == id || self.focus.mouse == id {
            self.home()
        }
        if let Some((_, queue)) = self.peers.remove(id) {
            queue.close()
        }
    }
    pub fn layout(&mut self, devices: &[Device]) {
        self.home();
        for d in devices {
            if let Some((p, _)) = self.peers.get_mut(&d.id) {
                p.side.clone_from(&d.side)
            }
        }
    }
    pub fn poll(&mut self) -> (bool, bool, Option<Point>) {
        (
            self.focus.mouse != LOCAL,
            self.focus.keyboard != LOCAL,
            self.warp.take(),
        )
    }
    #[cfg(windows)]
    pub fn return_pending(&self) -> bool {
        self.warp.is_some()
    }
    #[cfg(target_os = "linux")]
    pub fn local_key(&mut self, k: u16, down: bool) {
        if matches!(k, 87 | 88) || self.focus.keyboard != LOCAL {
            return;
        }
        if down {
            self.note_typing(k);
            self.keys.insert(k, LOCAL.into());
        } else {
            self.keys.remove(&k);
        }
    }
    #[cfg(target_os = "linux")]
    pub fn ungrab(&mut self) {
        if self.focus.keyboard == LOCAL {
            self.keys.clear()
        }
    }
    pub fn home(&mut self) {
        self.last_typing = None;
        self.focus.split = false;
        self.set_mouse(LOCAL, (self.local.w / 2, self.local.h / 2));
        self.set_keys(LOCAL)
    }
    pub fn follow(&mut self, policy: Follow) {
        if policy == self.policy {
            return;
        }
        self.policy = policy;
        self.last_typing = None;
        // A preference change is not an instruction to redirect a pinned keyboard.
        if !self.focus.split && policy == Follow::Always {
            self.set_keys(&self.focus.mouse.clone());
        }
    }
    pub fn note_typing(&mut self, key: u16) {
        if self.policy == Follow::Smart
            && matches!(key,2..=15|16..=28|30..=41|43..=53|55|57|71..=83|86|96|98|111)
        {
            self.last_typing = Some(Instant::now());
        }
    }
    pub fn primary_click(&mut self) {
        if !self.focus.split && self.keys.is_empty() && self.buttons.is_empty() {
            self.set_keys(&self.focus.mouse.clone());
            self.last_typing = None;
        }
    }
    pub fn split(&mut self, on: bool) {
        self.focus.split = on;
        if !on {
            self.set_keys(&self.focus.mouse.clone())
        }
    }
    pub fn target(&mut self, which: &str, id: &str) -> Result<()> {
        ensure!(id == LOCAL || self.online(id), tr!(not_online));
        ensure!(matches!(which, "mouse" | "keyboard"), tr!(choose_input));
        if which == "keyboard" {
            self.split(true);
            self.set_keys(id)
        } else {
            let d = if id == LOCAL {
                &self.local
            } else {
                &self.peers[id].0
            };
            self.set_mouse(id, (d.w / 2, d.h / 2))
        }
        Ok(())
    }
    fn set_keys(&mut self, id: &str) {
        if self.focus.keyboard == id {
            return;
        }
        if let Some((_, q)) = self.peers.get(&self.focus.keyboard) {
            q.push(Event::ReleaseKeys);
        }
        for owner in self.keys.values_mut() {
            if owner != LOCAL {
                owner.clear()
            }
        }
        self.focus.keyboard = id.into();
    }
    fn set_mouse(&mut self, id: &str, at: Point) {
        if self.focus.mouse == id {
            return;
        }
        self.crossings += 1;
        if let Some((_, q)) = self.peers.get(&self.focus.mouse) {
            q.push(Event::ReleaseMouse);
        }
        for owner in self.buttons.values_mut() {
            if owner != LOCAL {
                owner.clear()
            }
        }
        let together = self.focus.mouse == self.focus.keyboard;
        let follow = !self.focus.split
            && match self.policy {
                Follow::Always => true,
                Follow::Click => false,
                Follow::Smart => {
                    together
                        && self.keys.is_empty()
                        && self
                            .last_typing
                            .is_none_or(|t| t.elapsed() >= TYPING_WINDOW)
                }
            };
        self.focus.mouse = id.into();
        if id == LOCAL {
            self.warp = Some(at)
        } else {
            self.warp = None;
            self.pos = at;
            if !self.peers[id].1.enter(at) {
                self.home();
                return;
            }
        }
        if follow {
            self.set_keys(id)
        }
    }
    // OS callbacks give absolute desktop coordinates at home, deltas while away.
    // Only cross the edge that leads back to the host. Other edges are walls.
    pub fn motion(&mut self, x: i32, y: i32, dx: i32, dy: i32) -> bool {
        const INSET: i32 = 6;
        let (w, h) = (self.local.w, self.local.h);
        if self.focus.mouse == LOCAL {
            if self.warp.is_some()
                || !self.buttons.is_empty()
                || (!self.focus.split
                    && (self
                        .keys
                        .keys()
                        .any(|k| matches!(k, 29 | 42 | 54 | 56 | 97 | 100 | 125 | 126))
                        || self.policy == Follow::Always && !self.keys.is_empty()))
            {
                return false;
            }
            let mut target = None;
            for (p, _) in self.peers.values() {
                let (a, b) = (scale(x, w, p.w), scale(y, h, p.h));
                let dest = match p.side.as_str() {
                    "left" if x <= 0 && dx < 0 => (p.w - 1 - INSET, b),
                    "right" if x >= w - 1 && dx > 0 => (INSET, b),
                    "up" if y <= 0 && dy < 0 => (a, p.h - 1 - INSET),
                    "down" if y >= h - 1 && dy > 0 => (a, INSET),
                    _ => continue,
                };
                let strength = if p.side == "left" || p.side == "right" {
                    dx.unsigned_abs()
                } else {
                    dy.unsigned_abs()
                };
                if target.as_ref().is_none_or(|&(_, _, v)| strength > v) {
                    target = Some((p.id.clone(), dest, strength))
                }
            }
            if let Some((id, at, _)) = target {
                self.set_mouse(&id, at)
            }
            return self.focus.mouse != LOCAL;
        }
        let (p, q) = &self.peers[&self.focus.mouse];
        let a = self.pos.0.saturating_add(dx);
        let b = self.pos.1.saturating_add(dy);
        if self.buttons.is_empty() {
            let back = match p.side.as_str() {
                "left" if a >= p.w => Some((INSET, scale(b, p.h, h))),
                "right" if a < 0 => Some((w - 1 - INSET, scale(b, p.h, h))),
                "up" if b >= p.h => Some((scale(a, p.w, w), INSET)),
                "down" if b < 0 => Some((scale(a, p.w, w), h - 1 - INSET)),
                _ => None,
            };
            if let Some(at) = back {
                self.set_mouse(LOCAL, at);
                return true;
            }
        }
        let next = (a.clamp(0, p.w - 1), b.clamp(0, p.h - 1));
        if next != self.pos {
            self.pos = next;
            if !q.push(Event::Move(next.0, next.1)) {
                self.home()
            }
        }
        true
    }
    // A held input belongs to its original target. On focus loss, release it
    // remotely, swallow repeats and wait for the physical up before rearming.
    pub fn input(&mut self, event: Event) -> bool {
        if let Event::Key(code @ (87 | 88), down) = event {
            if !down {
                return self.keys.remove(&code).is_some();
            }
            if self.keys.contains_key(&code) {
                return true;
            }
            if code == 88 {
                if !self.focus.split && self.focus.mouse == LOCAL && self.focus.keyboard == LOCAL {
                    return false;
                }
                self.home();
            } else {
                if self.peers.is_empty() {
                    return false;
                }
                self.split(!self.focus.split);
            }
            self.keys.insert(code, String::new());
            return true;
        }
        match event {
            Event::Key(k, true) => self.note_typing(k),
            Event::Button(1, true) => self.primary_click(),
            _ => {}
        }
        let dest = match event {
            Event::Key(k, d) => owner(&mut self.keys, k, d, &self.focus.keyboard),
            Event::Button(k, d) => owner(&mut self.buttons, k, d, &self.focus.mouse),
            Event::Wheel(..) => Some(self.focus.mouse.clone()),
            _ => return false,
        };
        let Some(id) = dest else { return false };
        if id == LOCAL {
            return false;
        }
        if !id.is_empty() && event.valid(&self.local) && !self.peers[&id].1.push(event) {
            self.home()
        }
        true
    }
}

fn owner(held: &mut HashMap<u16, String>, code: u16, down: bool, to: &str) -> Option<String> {
    if down {
        Some(held.entry(code).or_insert_with(|| to.into()).clone())
    } else {
        held.remove(&code)
    }
}

#[cfg(test)]
mod tests;
