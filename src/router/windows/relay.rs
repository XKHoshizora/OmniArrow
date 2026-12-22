//! Session-local split between the Windows input owner and the LAN host.
//! Only the input owner runs the gesture and keyboard state machines.
//! The LAN host retains all identities and validates the destination of
//! every batch against the current generation of authenticated sessions.
use super::*;

#[cfg(test)]
mod tests;

const MAX_PEERS: usize = 64;
const MAX_EVENTS: usize = 96;
const MAX_AGE: Duration = Duration::from_millis(250);

#[derive(Default, PartialEq, Eq, Clone, Copy, Debug)]
pub(crate) enum Mode {
    #[default]
    Off,
    ElevatedApp,
    Suggested,
    Starting,
    Active,
    Stopping,
    Cancelled,
    Failed,
}

#[derive(Default)]
pub(super) struct Control {
    mode: Mode,
    hint: Option<Instant>,
    feedback: Option<Instant>,
    dirty: bool,
    resized: BTreeSet<usize>,
    changes: Vec<Change>,
    slots: Vec<String>,
    generation: u64,
}

#[derive(Serialize, Deserialize)]
enum Change {
    Follow(Follow),
    Pin(bool),
    Mouse(usize),
    Keyboard(usize),
    Expire(usize),
    Resize(usize, Geometry),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Panel {
    at: Position,
    geometry: Geometry,
    // X11 repeats held keys itself. Preserve that policy without disclosing
    // a host name, device identifier, address or OS version to the owner.
    self_repeats: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Desk {
    home: Position,
    panels: Vec<Panel>,
    follow: Follow,
}

// The host cannot send keys, clicks, paths or absolute pointer commands
// to the elevated process. Only local screen geometry and routing choices.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Plan {
    generation: u64,
    desk: Option<Desk>,
    changes: Vec<Change>,
}

#[derive(Serialize, Deserialize)]
enum Item {
    Input(Event, Enqueue, u32),
    Pulse,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Report {
    generation: u64,
    tick: u64,
    mouse: usize,
    keyboard: usize,
    pinned: bool,
    crossings: u64,
    recovery: Option<Recovery>,
    items: Vec<(usize, Item)>,
}

fn clock() -> u64 {
    // SAFETY: both processes use the same Windows monotonic uptime clock.
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }
}

impl Router {
    pub(crate) fn compatibility(&self) -> Mode {
        self.capture.relay.mode
    }

    pub(crate) fn compatibility_display(&self) -> Mode {
        let state = &self.capture.relay;
        let mode = if matches!(state.mode, Mode::Cancelled | Mode::Failed)
            && state
                .feedback
                .is_some_and(|at| at.elapsed() >= Duration::from_secs(12))
        {
            Mode::Off
        } else {
            state.mode
        };
        if mode == Mode::Off
            && state
                .hint
                .is_some_and(|at| at.elapsed() < Duration::from_secs(12))
            && self.focus.mouse == LOCAL
        {
            Mode::Suggested
        } else {
            mode
        }
    }

    pub(crate) fn can_suggest(&self, x: i32, y: i32) -> bool {
        let (w, h) = (self.local.w, self.local.h);
        self.compatibility_display() == Mode::Off
            && self.focus.mouse == LOCAL
            && !self.capture.offline()
            && !self.entry_pending()
            && !self.buttons.held()
            && self.routes.at(LOCAL).any(|link| {
                let on_edge = match link.other(LOCAL).1 {
                    "left" => x == 0,
                    "right" => x == w - 1,
                    "up" => y == 0,
                    "down" => y == h - 1,
                    _ => false,
                };
                on_edge && self.project(link, LOCAL, x, y).is_some()
            })
    }

    pub(crate) fn suggest_compatibility(&mut self) {
        self.capture.relay.hint = Some(Instant::now());
    }

    pub(super) fn clear_compatibility_hint(&mut self) {
        self.capture.relay.hint = None;
    }

    pub(in crate::router) fn relay_follow(&mut self, follow: Follow) -> bool {
        let state = &mut self.capture.relay;
        if !matches!(state.mode, Mode::Starting | Mode::Active) {
            return false;
        }
        if !state.dirty {
            if state.changes.len() < 32 {
                state.changes.push(Change::Follow(follow));
            } else {
                self.relay_changed();
            }
        }
        true
    }

    fn release_forwarded(&mut self) {
        self.capture.cancel_entry();
        self.buttons.interrupted();
        self.keyboard = Keyboard::default();
        self.focus = Focus::default();
        self.warp = None;
        for (_, out) in self.peers.values() {
            let mut b = out.buffer.lock();
            if !b.closed && !b.input_paused {
                b.cancel_input();
                out.notify_input();
            }
        }
        self.publish_board();
    }

    pub(in crate::router) fn stop_compatibility(&mut self) {
        if matches!(self.compatibility(), Mode::Active | Mode::Starting) {
            self.capture.relay.mode = Mode::Stopping;
            self.release_forwarded();
        }
    }

    pub(crate) fn request_compatibility(&mut self, enable: bool) -> Result<()> {
        let mode = self.compatibility();
        if !enable {
            self.stop_compatibility();
            return Ok(());
        }
        ensure!(
            matches!(mode, Mode::Off | Mode::Failed | Mode::Cancelled)
                && self.capture.pump == Pump::Running
                && !self.capture.offline()
                && self.peers.keys().any(|id| !self.paused.contains(id)),
            tr!(compat_host)
        );
        ensure!(
            self.focus.mouse == LOCAL
                && self.focus.keyboard == LOCAL
                && !self.entry_pending()
                && !self.buttons.held()
                && !self.keyboard.held(),
            tr!(compat_home)
        );
        self.capture.relay = Control {
            mode: Mode::Starting,
            dirty: true,
            ..Default::default()
        };
        self.dismiss_recovery();
        Ok(())
    }

    pub(crate) fn finish_compatibility(&mut self, outcome: Mode) {
        let stopped = self.compatibility() == Mode::Stopping;
        self.capture.relay = Control {
            mode: if stopped { Mode::Off } else { outcome },
            feedback: Some(Instant::now()),
            ..Default::default()
        };
        self.release_forwarded();
    }

    pub(in crate::router) fn relay_changed(&mut self) {
        self.capture.relay.hint = None;
        if matches!(self.compatibility(), Mode::Starting | Mode::Active) {
            self.capture.relay.dirty = true;
            self.capture.relay.changes.clear();
            self.capture.relay.resized.clear();
            self.release_forwarded();
            if !self.peers.keys().any(|id| !self.paused.contains(id)) {
                self.capture.relay.mode = Mode::Stopping;
            }
        }
    }

    // The input owner and LAN host alternate one plan and one report.
    // A monitor change during a round trip supersedes only pointer samples
    // for that slot. All other contacts and key leases remain independent.
    pub(in crate::router) fn relay_resize(&mut self, id: &str) -> bool {
        let state = &mut self.capture.relay;
        if !matches!(state.mode, Mode::Starting | Mode::Active | Mode::Stopping) {
            return false;
        }
        if !state.dirty
            && let Some(n) = state.slots.iter().position(|slot| slot == id)
        {
            state.resized.insert(n);
        }
        true
    }

    pub(crate) fn relay_action(
        &mut self,
        action: &str,
        which: &str,
        id: &str,
        split: bool,
    ) -> Result<bool> {
        if !matches!(
            self.compatibility(),
            Mode::Starting | Mode::Active | Mode::Stopping
        ) {
            return Ok(false);
        }
        if action == "home" {
            self.relay_changed();
            return Ok(true);
        }
        let state = &mut self.capture.relay;
        ensure!(
            state.mode == Mode::Active && !state.dirty && state.changes.len() < 32,
            tr!(input_retrying)
        );
        let change = if action == "split" {
            Change::Pin(split)
        } else {
            let slot = state
                .slots
                .iter()
                .position(|p| p == id)
                .ok_or_else(|| anyhow::anyhow!(tr!(not_online)))?;
            match which {
                "mouse" => Change::Mouse(slot),
                "keyboard" => Change::Keyboard(slot),
                _ => anyhow::bail!(tr!(choose_input)),
            }
        };
        state.changes.push(change);
        Ok(true)
    }

    pub(crate) fn relay_plan(&mut self) -> Result<Plan> {
        ensure!(
            matches!(self.compatibility(), Mode::Starting | Mode::Active),
            "ended"
        );
        let state = &mut self.capture.relay;
        let mut desk = None;
        if state.dirty {
            state.dirty = false;
            state.generation += 1;
            state.slots = vec![LOCAL.to_owned()];
            let mut panels = Vec::new();
            for (id, (dev, _)) in &self.peers {
                if !self.paused.contains(id) {
                    state.slots.push(id.clone());
                    panels.push(Panel {
                        at: *self
                            .positions
                            .get(id)
                            .ok_or_else(|| anyhow::anyhow!("layout"))?,
                        geometry: self.displays[id].clone(),
                        self_repeats: dev.os == "Linux",
                    });
                }
            }
            ensure!((1..=MAX_PEERS).contains(&panels.len()), "active screens");
            desk = Some(Desk {
                home: self.positions[LOCAL],
                panels,
                follow: self.policy,
            });
        }
        let mut changes: Vec<_> = std::mem::take(&mut state.resized)
            .into_iter()
            .map(|n| Change::Resize(n, self.displays[&state.slots[n]].clone()))
            .collect();
        changes.append(&mut state.changes);
        Ok(Plan {
            generation: state.generation,
            desk,
            changes,
        })
    }

    // Only the normal host owns network outboxes. The input worker never
    // receives device IDs, names, addresses or pairing material.
    pub(crate) fn accept_relay(&mut self, report: Report) -> Result<()> {
        ensure!(
            matches!(self.compatibility(), Mode::Starting | Mode::Active),
            "ended"
        );
        let state = &mut self.capture.relay;
        if state.dirty {
            // A stop, reclaim, pause, layout edit or reconnect supersedes
            // the in-flight batch, even when the device reused the same ID.
            return Ok(());
        }
        ensure!(
            report.generation == state.generation && report.items.len() <= MAX_EVENTS,
            "stale layout"
        );
        let elapsed = Duration::from_millis(clock().saturating_sub(report.tick));
        ensure!(elapsed < MAX_AGE, "late handoff");
        let slot = |n: usize| {
            state
                .slots
                .get(n)
                .ok_or_else(|| anyhow::anyhow!("invalid slot"))
        };
        let focus = Focus {
            mouse: slot(report.mouse)?.clone(),
            keyboard: slot(report.keyboard)?.clone(),
            split: report.pinned,
        };
        for (n, item) in report.items {
            let (dev, out) = self
                .peers
                .get(slot(n)?)
                .ok_or_else(|| anyhow::anyhow!("peer gone"))?;
            match item {
                Item::Pulse => out.pulse(),
                Item::Input(event, mode, age) => {
                    if event.pointer_sample() && state.resized.contains(&n) {
                        continue;
                    }
                    let age = elapsed + Duration::from_millis(u64::from(age));
                    ensure!(
                        age < MAX_AGE && event.valid(dev) && event != Event::Ping,
                        "invalid/late input"
                    );
                    if let Event::Move(x, y) = event {
                        ensure!(self.displays[&dev.id].visible((x, y)), "invalid landing");
                    }
                    let at = Instant::now()
                        .checked_sub(age)
                        .ok_or_else(|| anyhow::anyhow!("clock"))?;
                    ensure!(out.enqueue_at(event, mode, at), "closed queue");
                }
            }
        }
        for (n, id) in state.slots.iter().enumerate().skip(1) {
            let mut b = self.peers[id].1.buffer.lock();
            if std::mem::take(&mut b.keys.interrupted) {
                state.changes.push(Change::Expire(n));
            }
        }
        state.mode = Mode::Active;
        self.crossings = self.crossings.saturating_add(report.crossings);
        if self.focus != focus {
            self.focus = focus;
            self.publish_board();
        }
        match report.recovery {
            Some(kind) if self.recovery() != Some(kind) => self.capture.notice(kind),
            None => self.dismiss_recovery(),
            _ => {}
        }
        Ok(())
    }
}

// The input side has only a bounded, anonymous view of the workspace.
#[derive(Default)]
pub(crate) struct Source {
    generation: u64,
    slots: Vec<String>,
}

impl Source {
    fn slot(&self, n: usize) -> Result<&str> {
        self.slots
            .get(n)
            .map(String::as_str)
            .ok_or_else(|| anyhow::anyhow!("slot"))
    }

    pub(crate) fn update(&mut self, router: &mut Router, plan: Plan) -> Result<()> {
        if let Some(desk) = plan.desk {
            ensure!(
                plan.generation == self.generation + 1
                    && (1..=MAX_PEERS).contains(&desk.panels.len()),
                "screen count"
            );
            let mut positions = Positions::from([(LOCAL.to_owned(), desk.home)]);
            let mut peers = Vec::new();
            let mut displays = BTreeMap::from([(LOCAL.to_owned(), router.geometry().clone())]);
            self.slots = vec![LOCAL.to_owned()];
            for (i, panel) in desk.panels.into_iter().enumerate() {
                let (w, h) = panel.geometry.size();
                let id = format!("{i:02}");
                displays.insert(id.clone(), panel.geometry);
                self.slots.push(id.clone());
                positions.insert(id.clone(), panel.at);
                peers.push(Device {
                    id,
                    os: if panel.self_repeats { "Linux" } else { "" }.into(),
                    w,
                    h,
                    ..Default::default()
                });
            }
            ensure!(crate::layout::valid(&positions, &peers), "invalid layout");
            router.home();
            router.peers.clear();
            router.displays = displays;
            router.layout(positions, BTreeSet::new());
            for peer in peers {
                let out = Arc::new(Outbox {
                    local_writer: Some(std::thread::current()),
                    ..Default::default()
                });
                out.enable_key_guard();
                router.peers.insert(peer.id.clone(), (peer, out));
            }
            router.rebuild();
            router.follow(desk.follow);
            self.generation = plan.generation;
        }
        ensure!(
            self.generation != 0
                && plan.generation == self.generation
                && plan.changes.len() <= 32 + 2 * MAX_PEERS,
            "generation"
        );
        for change in plan.changes {
            match change {
                Change::Follow(f) => router.follow(f),
                Change::Pin(pin) => router.split(pin),
                Change::Mouse(n) => router.target("mouse", self.slot(n)?)?,
                Change::Keyboard(n) => router.target("keyboard", self.slot(n)?)?,
                Change::Resize(n, map) => {
                    ensure!(n != 0, "invalid resize");
                    let id = self.slot(n)?;
                    router.peers[id].1.buffer.lock().discard_pointer_samples();
                    router.install_peer_geometry(id, map, true);
                }
                Change::Expire(n) => {
                    ensure!(n != 0, "invalid expiration");
                    if self.slot(n)? == router.focus.keyboard {
                        router.keyboard.cancel_remote();
                        let mut b = router.peers[&router.focus.keyboard].1.buffer.lock();
                        b.abandon_keys();
                        b.events.push_front(Event::ReleaseKeys.into());
                    }
                }
            }
        }
        Ok(())
    }

    pub(crate) fn report(&self, router: &mut Router) -> Result<Report> {
        let index = |id: &str| {
            self.slots
                .iter()
                .position(|x| x == id)
                .ok_or_else(|| anyhow::anyhow!("stale owner"))
        };
        let mut report = Report {
            generation: self.generation,
            tick: clock(),
            mouse: index(&router.focus.mouse)?,
            keyboard: index(&router.focus.keyboard)?,
            pinned: router.focus.split,
            crossings: std::mem::take(&mut router.crossings),
            recovery: router.recovery(),
            items: Vec::new(),
        };
        let now = Instant::now();
        for (n, id) in self.slots.iter().enumerate().skip(1) {
            let mut b = router.peers[id].1.buffer.lock();
            ensure!(!b.closed, "local queue");
            while report.items.len() < MAX_EVENTS {
                if let Some(KeySignal::Pulse) = b.take_signal(now) {
                    report.items.push((n, Item::Pulse));
                } else if let Some(pending) = b.events.pop_front() {
                    let age = now.saturating_duration_since(pending.queued);
                    ensure!(age < MAX_AGE, "expired input");
                    report.items.push((
                        n,
                        Item::Input(pending.event, pending.mode, age.as_millis() as u32),
                    ));
                } else {
                    break;
                }
            }
            if !b.events.is_empty() {
                std::thread::current().unpark();
            }
        }
        Ok(report)
    }
}
