//! Physical focus and geometry. No I/O, OS calls or blocking socket writes here.
use crate::display::Geometry;
use crate::layout::{Position, Positions, Routes};
use anyhow::{Result, ensure};
use parking_lot::{Condvar, Mutex};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};

mod buttons;
use buttons::{Buttons, Delivery};
mod displays;
pub(crate) use displays::DisplayChange;
mod guard;
pub(crate) use guard::{KEY_LEASE, KeySignal};
mod keyboard;
use keyboard::{Keyboard, Route};
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::{Recovery, relay};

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

/// A receiver sees only its own position relative to the host. No identifiers,
/// names or positions of other connected machines cross the link.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Owner {
    Host,
    Here,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Board {
    pub offset: Position,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_size: Option<Point>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub paused: bool,
    mouse: Owner,
    keyboard: Owner,
    split: bool,
    pub mode: Follow,
}

impl Board {
    pub fn focus(self, host: &str) -> Focus {
        let local_id = |owner| match owner {
            Owner::Here => LOCAL.to_owned(),
            Owner::Host => host.to_owned(),
            Owner::Other => String::new(),
        };
        Focus {
            mouse: local_id(self.mouse),
            keyboard: local_id(self.keyboard),
            split: self.split,
        }
    }
}

// This window is sampled exactly once per crossing. There is no delayed
// transfer: a pause in typing cannot move a subsequent key to another screen.
const TYPING_WINDOW: Duration = Duration::from_millis(900);

// A Wi-Fi peer can defer the first packet after a pause. Allow a longer
// pause while typing on that peer, but never keep an idle device awake
// just because it has focus or a running preview.
const ACTIVE_AFTER_INPUT: Duration = Duration::from_secs(5);
const ACTIVE_AFTER_KEY: Duration = Duration::from_secs(30);
const ACTIVE_PING_INTERVAL: Duration = Duration::from_millis(80);
const IDLE_PING_INTERVAL: Duration = Duration::from_millis(700);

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
    pub fn pointer_sample(self) -> bool {
        matches!(self, Self::Move(..) | Self::Button(..) | Self::Wheel(..))
    }
    pub fn valid_key(k: u16) -> bool {
        matches!(k,1..=83|86..=88|96..=111|119|125..=127)
    }
    pub fn valid(self, d: &Device) -> bool {
        match self {
            Self::Move(x, y) => (0..d.w).contains(&x) && (0..d.h).contains(&y),
            Self::Button(k, _) => matches!(k, 1..=3),
            Self::Key(k, _) => Self::valid_key(k),
            Self::Wheel(x, y) => x.unsigned_abs() <= 32 && y.unsigned_abs() <= 32,
            _ => true,
        }
    }
}

// Time is local only. An expired group of keystrokes must never be typed
// into a window that might have acquired focus while the writer was stuck.
struct Pending {
    event: Event,
    queued: Instant,
    #[cfg(windows)]
    mode: Enqueue,
}

impl From<Event> for Pending {
    fn from(event: Event) -> Self {
        Self {
            event,
            queued: Instant::now(),
            #[cfg(windows)]
            mode: Enqueue::Normal,
        }
    }
}

#[derive(Default)]
struct Buffer {
    display: Option<DisplayChange>,
    requested: u64,
    acknowledged: u64,
    events: VecDeque<Pending>,
    keys: guard::Delivery,
    board: Option<Board>,
    pictures: VecDeque<Vec<u8>>,
    view_commands: VecDeque<Vec<u8>>,
    merge_motion: bool,
    input_paused: bool,
    last_activity: Option<Instant>,
    last_key: Option<Instant>,
    end: Option<SessionEnd>,
    closed: bool,
}
impl Buffer {
    fn discard_pointer_samples(&mut self) {
        self.events.retain(|item| !item.event.pointer_sample());
        self.merge_motion = false;
    }

    // Keep the session, view commands and pending picture. An input barrier
    // replaces the queue, so even a full queue has room for both releases.
    fn cancel_input(&mut self) {
        self.events.clear();
        self.merge_motion = false;
        self.last_key = None;
        self.keys.stop_pulses();
        self.events
            .extend([Event::ReleaseKeys, Event::ReleaseMouse].map(Pending::from));
    }

    // An unsent press represents the current hold until a matching release.
    // Motion, clicks and other keys may be interleaved with auto-repeat.
    // Only scan the bounded pending queue, never the history of sent input.
    fn has_pending_press(&self, code: u16) -> bool {
        for item in self.events.iter().rev() {
            match item.event {
                Event::Key(k, down) if k == code => return down,
                Event::ReleaseKeys => return false,
                _ => {}
            }
        }
        false
    }

    fn idle_wait(&self, now: Instant) -> Duration {
        let recent = |at: Option<Instant>, window| {
            at.is_some_and(|at| now.saturating_duration_since(at) < window)
        };
        if recent(self.last_activity, ACTIVE_AFTER_INPUT) || recent(self.last_key, ACTIVE_AFTER_KEY)
        {
            ACTIVE_PING_INTERVAL
        } else {
            IDLE_PING_INTERVAL
        }
    }
}
#[derive(Default)]
pub struct Outbox {
    pub activity: crate::activity::Activity,
    #[cfg(windows)]
    local_writer: Option<std::thread::Thread>,
    send_board: bool,
    buffer: Mutex<Buffer>,
    ready: Condvar,
}
pub enum Packet {
    Input(Event),
    Guard(KeySignal),
    Board(Board),
    Display(DisplayChange),
    Picture(Vec<u8>),
    End(SessionEnd),
}

#[cfg_attr(windows, derive(Serialize, Deserialize))]
#[derive(Clone, Copy)]
enum Enqueue {
    Normal,
    Seam,
    ContinuingHold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionEnd {
    Disconnect,
    HostPaused,
}
impl Outbox {
    fn notify_input(&self) {
        #[cfg(windows)]
        if let Some(writer) = &self.local_writer {
            writer.unpark();
            return;
        }
        self.ready.notify_one();
    }

    pub fn new(send_board: bool) -> Self {
        Self {
            send_board,
            ..Self::default()
        }
    }

    // Replace stale layout changes. Serialization happens on the writer
    // thread, never in a native input callback.
    fn publish(&self, board: Board) {
        let mut b = self.buffer.lock();
        if !b.closed {
            b.board = Some(board);
            self.ready.notify_one();
        }
    }
    // Send a distinct, authenticated end-of-session marker. A transport
    // failure before delivery is still an unplanned interruption.
    fn finish(&self, reason: SessionEnd) {
        let mut b = self.buffer.lock();
        if !b.closed {
            b.end = Some(reason);
            b.closed = true;
            self.ready.notify_all();
        }
    }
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
    // A deliberate pause is a cancellation barrier, even if the writer is
    // behind. Discard only queued input. Release anything already delivered
    // and leave frame demand, grants, thumbnails and the session untouched.
    fn pause_input(&self, paused: bool) {
        let mut b = self.buffer.lock();
        if b.closed || b.input_paused == paused {
            return;
        }
        b.input_paused = paused;
        if paused {
            b.cancel_input();
            self.ready.notify_one();
        }
    }
    fn push(&self, e: Event) -> bool {
        self.enqueue(e, Enqueue::Normal)
    }
    fn key(&self, e: Event, held: bool) -> bool {
        self.enqueue(
            e,
            if held {
                Enqueue::ContinuingHold
            } else {
                Enqueue::Normal
            },
        )
    }
    // The receiver must see the seam before later motion, even if the
    // writer was asleep when a high polling rate mouse crossed the edge.
    fn enter(&self, at: Point) -> bool {
        self.enqueue(Event::Move(at.0, at.1), Enqueue::Seam)
    }
    fn enqueue(&self, e: Event, mode: Enqueue) -> bool {
        self.enqueue_at(e, mode, Instant::now())
    }
    fn enqueue_at(&self, e: Event, mode: Enqueue, queued: Instant) -> bool {
        let mut b = self.buffer.lock();
        if b.closed {
            return false;
        }
        if b.input_paused {
            return matches!(e, Event::ReleaseKeys | Event::ReleaseMouse);
        }
        // A receiver reset can race the very small interval between the
        // router checking for an interruption and acquiring this lock.
        if matches!(e, Event::Key(..)) && b.keys.interrupted {
            return true;
        }
        if matches!(e, Event::ReleaseKeys | Event::Key(_, false))
            && !matches!(mode, Enqueue::ContinuingHold)
        {
            b.keys.stop_pulses();
        }
        let motion = !matches!(mode, Enqueue::Seam) && matches!(e, Event::Move(..));
        // Never let typematic copies build up behind a stalled writer. A
        // physical second press has an intervening up and is never coalesced.
        if let Event::Key(code, true) = e
            && b.has_pending_press(code)
        {
            return true;
        }
        if motion && b.merge_motion {
            b.events.pop_back();
        }
        if b.events.len() >= 256 {
            b.closed = true;
            self.ready.notify_all();
            return false;
        }
        b.events.push_back(Pending {
            event: e,
            queued,
            #[cfg(windows)]
            mode,
        });
        b.merge_motion = motion;
        self.notify_input();
        true
    }
    pub fn close(&self) {
        let mut b = self.buffer.lock();
        b.closed = true;
        b.events.clear();
        b.board = None;
        b.pictures.clear();
        b.view_commands.clear();
        self.ready.notify_all();
    }
    #[cfg(test)]
    pub fn next(&self) -> Option<Event> {
        match self.packet()? {
            Packet::Input(event) => Some(event),
            Packet::Guard(_) => panic!("unexpected keyboard control"),
            Packet::Board(_) => panic!("unexpected board"),
            Packet::Display(_) => panic!("unexpected display change"),
            Packet::Picture(_) => panic!("unexpected thumbnail"),
            Packet::End(_) => panic!("unexpected session end"),
        }
    }
    pub fn packet(&self) -> Option<Packet> {
        let mut b = self.buffer.lock();
        if b.events.is_empty()
            && b.keys.signal.is_none()
            && b.board.is_none()
            && b.display.is_none()
            && b.pictures.is_empty()
            && b.view_commands.is_empty()
            && !b.closed
        {
            let delay = b.idle_wait(Instant::now());
            self.ready.wait_for(&mut b, delay);
        }
        if let Some(reason) = b.end.take() {
            Some(Packet::End(reason))
        } else if b.closed {
            None
        } else if let Some(signal) = b.take_signal(Instant::now()) {
            Some(Packet::Guard(signal))
        } else if let Some(change) = b.display.take() {
            Some(Packet::Display(change))
        } else if let Some(e) = b.pop_fresh(Instant::now()) {
            // Set this on the writer, outside the input hook. Heartbeats,
            // layout changes and preview traffic must never extend the tail.
            match e {
                Event::Key(..) => {
                    let now = Instant::now();
                    b.last_activity = Some(now);
                    b.last_key = Some(now);
                }
                Event::Move(..) | Event::Button(..) | Event::Wheel(..) => {
                    b.last_activity = Some(Instant::now());
                }
                Event::ReleaseKeys => b.last_key = None,
                Event::ReleaseMouse | Event::Ping => {}
            }
            Some(Packet::Input(e))
        } else if let Some(board) = b.board.take() {
            Some(Packet::Board(board))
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
    displays: BTreeMap<String, Geometry>,
    positions: Positions,
    paused: BTreeSet<String>,
    routes: Routes,
    peers: BTreeMap<String, (Device, Arc<Outbox>)>,
    pub focus: Focus,
    pub crossings: u64,
    policy: Follow,
    keyboard: Keyboard,
    #[cfg(windows)]
    keyboard_epoch: u64,
    #[cfg(windows)]
    keyboard_activity: Option<Instant>,
    #[cfg(windows)]
    capture: windows::CaptureState,
    pos: Point,
    warp: Option<Point>,
    buttons: Buttons,
}

impl Router {
    pub fn finish(&mut self) -> bool {
        #[cfg(windows)]
        self.stop_compatibility();
        self.home();
        for (_, queue) in self.peers.values() {
            queue.finish(SessionEnd::HostPaused);
        }
        !self.peers.is_empty()
    }
    pub fn finish_peer(&mut self, id: &str) {
        if let Some((_, queue)) = self.peers.get(id) {
            queue.finish(SessionEnd::Disconnect);
        }
        self.disconnect(id);
    }
    pub fn new(local: Device) -> Self {
        Self {
            displays: BTreeMap::from([(LOCAL.into(), Geometry::single(local.w, local.h))]),
            local,
            positions: Positions::from([(LOCAL.into(), Position::default())]),
            peers: BTreeMap::new(),
            paused: BTreeSet::new(),
            routes: Routes::default(),
            focus: Focus::default(),
            crossings: 0,
            policy: Follow::default(),
            keyboard: Keyboard::default(),
            #[cfg(windows)]
            keyboard_epoch: 0,
            #[cfg(windows)]
            keyboard_activity: None,
            #[cfg(windows)]
            capture: windows::CaptureState::default(),
            pos: (0, 0),
            warp: None,
            buttons: Buttons::default(),
        }
    }
    #[cfg(test)]
    pub fn connect(&mut self, d: Device, out: Arc<Outbox>) {
        let geometry = Geometry::single(d.w, d.h);
        self.connect_display(d, out, geometry);
    }
    pub fn connect_display(&mut self, mut d: Device, out: Arc<Outbox>, geometry: Geometry) {
        (d.w, d.h) = geometry.size();
        let home = self.positions[LOCAL];
        self.positions
            .entry(d.id.clone())
            .or_insert_with(|| home.step(&d.side));
        // Only the host adds an authenticated peer to the router. Cover
        // its first handoff too, including a reconnect with no input yet.
        out.pause_input(self.paused.contains(&d.id));
        out.buffer.lock().last_activity = Some(Instant::now());
        out.ready.notify_one();
        self.displays.insert(d.id.clone(), geometry);
        self.peers.insert(d.id.clone(), (d, out));
        self.rebuild();
    }
    fn publish_board(&self) {
        let home = self.positions[LOCAL];
        for (id, (_, out)) in &self.peers {
            if !out.send_board {
                continue;
            }
            let Some(pos) = self.positions.get(id) else {
                continue;
            };
            let owner = |target: &str| match target {
                LOCAL => Owner::Host,
                t if t == id => Owner::Here,
                _ => Owner::Other,
            };
            out.publish(Board {
                host_size: Some(self.geometry().size()),
                offset: Position {
                    x: pos.x - home.x,
                    y: pos.y - home.y,
                },
                paused: self.paused.contains(id),
                mouse: owner(&self.focus.mouse),
                keyboard: owner(&self.focus.keyboard),
                split: self.focus.split,
                mode: self.policy,
            });
        }
    }
    pub fn online(&self, id: &str) -> bool {
        self.peers.contains_key(id)
    }
    // A late reader from a closed transport must never drop its replacement.
    pub fn disconnected(&mut self, id: &str, out: &Arc<Outbox>) {
        if self
            .peers
            .get(id)
            .is_some_and(|(_, current)| Arc::ptr_eq(current, out))
        {
            self.disconnect(id);
        }
    }
    fn disconnect(&mut self, id: &str) {
        if self.focus.keyboard == id
            || self.focus.mouse == id
            || !self.routes.reaches_without(LOCAL, &self.focus.mouse, id)
        {
            self.home()
        }
        if let Some((_, queue)) = self.peers.remove(id) {
            self.displays.remove(id);
            queue.close();
            self.rebuild();
        }
    }
    fn rebuild(&mut self) {
        #[cfg(windows)]
        {
            self.capture.cancel_entry();
            self.relay_changed();
        }
        self.routes = Routes::from(&self.positions, |id| {
            id == LOCAL || (self.online(id) && !self.paused.contains(id))
        });
        self.publish_board();
    }
    pub fn layout(&mut self, positions: Positions, paused: BTreeSet<String>) {
        self.positions = positions;
        for id in self.paused.symmetric_difference(&paused) {
            if let Some((_, queue)) = self.peers.get(id) {
                queue.pause_input(paused.contains(id));
            }
        }
        self.paused = paused;
        // A pause can target a pinned keyboard without disturbing the mouse
        // on another computer, or vice versa. Resuming never steals focus.
        let mouse = self.paused.contains(&self.focus.mouse);
        let keyboard = self.paused.contains(&self.focus.keyboard);
        let pinned = self.focus.split;
        if mouse {
            self.focus.split = true;
            self.set_mouse(LOCAL, self.displays[LOCAL].center());
        }
        if keyboard {
            self.set_keys(LOCAL);
        }
        if mouse || keyboard {
            self.focus.split = pinned && !keyboard;
            self.keyboard.clear_typing();
        }
        self.rebuild();
    }
    #[cfg(test)]
    fn positions(&mut self, positions: Positions) {
        self.layout(positions, self.paused.clone());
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
        if self.focus.keyboard == LOCAL {
            self.keyboard.local_key(k, down);
        }
    }
    #[cfg(target_os = "linux")]
    pub fn ungrab(&mut self) {
        if self.focus.keyboard == LOCAL {
            self.keyboard.ungrab();
        }
    }
    pub fn home(&mut self) {
        // Explicit reclaim or capture failure can cut a chord in half.
        // Discard that batch before set_keys queues its release. Never
        // replay just the letter of a shortcut after dropping its modifier.
        if self.keyboard.remote_held()
            && let Some((_, out)) = self.peers.get(&self.focus.keyboard)
        {
            out.buffer.lock().abandon_keys();
        }
        self.keyboard.clear_typing();
        self.focus.split = false;
        self.set_mouse(LOCAL, self.displays[LOCAL].center());
        self.set_keys(LOCAL);
        self.publish_board()
    }
    pub fn follow(&mut self, policy: Follow) {
        if policy == self.policy {
            return;
        }
        self.policy = policy;
        #[cfg(windows)]
        if self.relay_follow(policy) {
            self.publish_board();
            return;
        }
        self.keyboard.clear_typing();
        // A preference change is not an instruction to redirect a pinned keyboard.
        if !self.focus.split && policy == Follow::Always {
            self.set_keys(&self.focus.mouse.clone());
        }
        self.publish_board();
    }
    pub fn primary_click(&mut self) {
        self.sync_keyboard();
        #[cfg(windows)]
        if self.focus.mouse == self.focus.keyboard
            && self.focus.keyboard != LOCAL
            && !self.keyboard.held()
            && !self.buttons.held()
            && self
                .keyboard_activity
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(1))
        {
            // A new text field on the same receiver is also an opportunity
            // to repair a silent listener. Don't churn hooks on double-clicks.
            self.request_keyboard_check();
        }
        if !self.focus.split
            && !self.buttons.held()
            && self
                .keyboard
                .allow_click(&self.focus.keyboard, &self.focus.mouse)
        {
            self.set_keys(&self.focus.mouse.clone());
            self.keyboard.clear_typing();
        }
    }
    pub fn split(&mut self, on: bool) {
        self.focus.split = on;
        if !on {
            self.set_keys(&self.focus.mouse.clone())
        }
        self.publish_board();
    }
    pub fn target(&mut self, which: &str, id: &str) -> Result<()> {
        ensure!(id == LOCAL || self.online(id), tr!(not_online));
        ensure!(!self.paused.contains(id), tr!(controls_paused));
        #[cfg(windows)]
        ensure!(id == LOCAL || !self.capture.offline(), tr!(input_retrying));
        ensure!(matches!(which, "mouse" | "keyboard"), tr!(choose_input));
        if which == "keyboard" {
            self.split(true);
            self.set_keys(id)
        } else {
            self.set_mouse(id, self.displays[id].center())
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
        self.keyboard.cancel_remote();
        self.focus.keyboard = id.into();
        #[cfg(windows)]
        {
            self.request_keyboard_check();
            self.dismiss_recovery();
        }
        self.publish_board();
    }
    fn set_mouse(&mut self, id: &str, at: Point) {
        #[cfg(windows)]
        if self.capture.stage(&self.focus.mouse, id, at) {
            return;
        }
        self.commit_mouse(id, at);
    }
    fn commit_mouse(&mut self, id: &str, at: Point) {
        if self.focus.mouse == id {
            return;
        }
        self.crossings += 1;
        if let Some((_, q)) = self.peers.get(&self.focus.mouse) {
            q.push(Event::ReleaseMouse);
        }
        self.buttons.cancel_remote();
        let follow = !self.focus.split && self.keyboard.follow_crossing(self.policy);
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
        self.publish_board();
    }
    // OS callbacks give absolute desktop coordinates at home, deltas while away.
    pub fn motion(&mut self, x: i32, y: i32, dx: i32, dy: i32) -> bool {
        #[cfg(windows)]
        if self.capture.offline() || self.entry_pending() {
            return self.entry_pending();
        }
        let local = self.focus.mouse == LOCAL;
        if local && !self.focus.split && self.keyboard.remote_held() {
            self.sync_keyboard();
        }
        if local
            && (self.warp.is_some()
                || self.buttons.held()
                || (!self.focus.split
                    && (self.keyboard.modifier_held()
                        || self.policy == Follow::Always && self.keyboard.held())))
        {
            return false;
        }
        let (a, b) = if local {
            (x, y)
        } else {
            (self.pos.0.saturating_add(dx), self.pos.1.saturating_add(dy))
        };
        let from = self.focus.mouse.as_str();
        let surface = &self.displays[from];
        let (width, height) = surface.size();
        let margin = i32::from(!local);
        let left = a <= -margin && dx < 0;
        let right = a >= width - 1 + margin && dx > 0;
        let up = b <= -margin && dy < 0;
        let down = b >= height - 1 + margin && dy > 0;
        if !self.buttons.held() && (left || right || up || down) {
            let mut target = None;
            for link in self.routes.at(from) {
                let (id, edge) = link.other(from);
                let strength = match edge {
                    "left" if left => dx.unsigned_abs(),
                    "right" if right => dx.unsigned_abs(),
                    "up" if up => dy.unsigned_abs(),
                    "down" if down => dy.unsigned_abs(),
                    _ => continue,
                };
                if let Some(at) = self.project(link, from, a, b)
                    && target.is_none_or(|(_, _, v)| strength > v)
                {
                    target = Some((id, at, strength));
                }
            }
            if let Some((id, at, _)) = target {
                let id = id.to_owned();
                self.sync_keyboard();
                self.set_mouse(&id, at);
                #[cfg(windows)]
                if self.entry_pending() {
                    return true;
                }
                return !local || self.focus.mouse != LOCAL;
            }
        }
        if local {
            return false;
        }
        let q = &self.peers[&self.focus.mouse].1;
        let next = surface.nearest((a, b));
        if next != self.pos {
            self.pos = next;
            if !q.push(Event::Move(next.0, next.1)) {
                self.home()
            }
        }
        true
    }
    // Key repeats and mouse contacts have different rearming rules.
    pub fn input(&mut self, event: Event) -> bool {
        if let Event::Key(code, down) = event {
            #[cfg(windows)]
            {
                self.keyboard_activity = Some(Instant::now());
            }
            self.sync_keyboard();
            let home =
                !self.focus.split && self.focus.mouse == LOCAL && self.focus.keyboard == LOCAL;
            // Reclaim must consume F12 even during the pending OS operation.
            // Repeats of a key already held on this machine remain local.
            #[cfg(windows)]
            let home = home && !self.entry_pending();
            #[cfg(windows)]
            if down && self.entry_pending() && !self.keyboard.tracks(code) {
                self.capture.cancel_entry();
            }
            match self.keyboard.route(
                code,
                down,
                &self.focus.keyboard,
                !self.routes.links.is_empty(),
                home,
            ) {
                Route::Local => return false,
                Route::Consume => {}
                Route::TogglePin => self.split(!self.focus.split),
                Route::Home => self.home(),
                Route::Peer { id, repeat } => {
                    if let Some((device, queue)) = self.peers.get(&id) {
                        // A Windows key held down already repeats in X11. Keep
                        // the original down/up and let X11 own that repeat.
                        if repeat && self.local.os == "Windows" && device.os == "Linux" {
                            return true;
                        }
                        if event.valid(&self.local)
                            && !queue.key(event, down || self.keyboard.remote_held())
                        {
                            self.home();
                        }
                    } else {
                        self.home();
                    }
                }
            }
            return true;
        }
        #[cfg(windows)]
        if matches!(event, Event::Button(_, true) | Event::Wheel(..)) {
            self.capture.cancel_entry();
        }
        if event == Event::Button(1, true) {
            self.primary_click();
        }
        let id = match event {
            Event::Button(k, d) => match self.buttons.route(k, d, &self.focus.mouse) {
                Delivery::Local => return false,
                Delivery::Consume => return true,
                Delivery::Peer(id) => id,
            },
            Event::Wheel(..) if self.focus.mouse != LOCAL => self.focus.mouse.clone(),
            _ => return false,
        };
        if event.valid(&self.local) && !self.peers[&id].1.push(event) {
            self.home()
        }
        true
    }
}

// Only the Windows capture adapter can corroborate a missed local key-up.
#[cfg(windows)]
impl Router {
    fn request_keyboard_check(&mut self) {
        self.keyboard_epoch = self.keyboard_epoch.wrapping_add(1);
        self.keyboard_activity = Some(Instant::now());
    }

    pub fn keyboard_epoch(&self) -> u64 {
        self.keyboard_epoch
    }

    pub fn capture_interrupted(&mut self, held: impl Iterator<Item = (u16, bool)>) {
        // Keep the transport and the layout. Only in-flight input is
        // cancelled. Never replay a stroke that might have reached Windows.
        self.note_capture_fault();
        self.home();
        self.keyboard.recover(held);
        self.capture.notice(Recovery::Keyboard);
    }

    pub fn input_desktop_lost(&mut self) {
        self.capture.desktop_inactive = true;
        self.capture.cancel_entry();
        // A desktop switch can hide any pending releases, including local
        // modifiers and mouse buttons. No hold crosses this boundary.
        if self.focus.mouse != LOCAL || self.focus.keyboard != LOCAL {
            self.capture_interrupted(std::iter::empty());
        } else {
            self.keyboard = Keyboard::default();
        }
        self.buttons.interrupted();
        self.warp = None;
    }

    pub fn clear_released_local_key(&mut self, code: u16) {
        self.keyboard.clear_released_local_key(code);
    }
}

#[cfg(test)]
impl Outbox {
    pub fn pending_input(&self) -> usize {
        self.buffer.lock().events.len()
    }
    fn events(&self) -> Vec<Event> {
        self.buffer
            .lock()
            .events
            .iter()
            .map(|item| item.event)
            .collect()
    }
}

#[cfg(test)]
mod tests;
