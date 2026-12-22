//! One authenticated, ordered connection per peer. The host never accepts
//! reverse input. A completed Noise handshake alone does not authorize input.
use crate::{
    display::Geometry,
    preview::Peer,
    router::{
        Board, Device, DisplayChange, Event, KEY_LEASE, KeySignal, Outbox, Packet, SessionEnd,
        Shared,
    },
};
use anyhow::{Context, Result, bail, ensure};
use parking_lot::Mutex;
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use std::{
    io::{ErrorKind, Read, Write},
    net::{Shutdown, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

mod device;
mod key_guard;
#[cfg(test)]
mod tests;
mod tls;
pub use device::{Identity, identity};

const PATTERN: &str = "Noise_XX_25519_ChaChaPoly_BLAKE2s";
const PROTOCOL: &[u8] = b"OmniArrow/LAN/3/TLS13/X25519MLKEM768/ML-DSA-65";
#[cfg(test)]
pub(crate) const KEY_EXCHANGE: &str = "X25519MLKEM768";
const MAX: usize = 2048;
const BOARD: u8 = 4;
const DISPLAY: u8 = 9;
const IDLE: Duration = Duration::from_secs(3);
pub const WAIT: u8 = 0;
pub const YES: u8 = 1;
pub const NO: u8 = 2;

fn frame(mut s: &TcpStream, bytes: &[u8]) -> Result<()> {
    ensure!(bytes.len() <= MAX, "frame too large");
    let mut packet = [0; MAX + 2];
    packet[..2].copy_from_slice(&(bytes.len() as u16).to_be_bytes());
    packet[2..2 + bytes.len()].copy_from_slice(bytes);
    s.write_all(&packet[..2 + bytes.len()])?;
    Ok(())
}

// Limit the entire frame lifetime, including partial reads.
fn receive<'a>(mut s: &TcpStream, buf: &'a mut [u8; MAX], timeout: Duration) -> Result<&'a [u8]> {
    let start = Instant::now();
    let mut need = 2;
    let mut got = 0;
    loop {
        let remaining = timeout
            .checked_sub(start.elapsed())
            .context("frame timeout")?;
        s.set_read_timeout(Some(remaining))?;
        let n = s.read(&mut buf[got..need])?;
        ensure!(n != 0, "peer disconnected");
        got += n;
        if got == need {
            if start.elapsed() > timeout {
                bail!("frame timeout")
            }
            if need != 2 {
                return Ok(&buf[..got]);
            }
            need = u16::from_be_bytes([buf[0], buf[1]]) as usize;
            ensure!((16..=MAX).contains(&need), "invalid frame length");
            got = 0;
        }
    }
}

const GOODBYE: u8 = 3;
const HOST_PAUSED: u8 = 5;

pub struct Session {
    stream: Arc<TcpStream>,
    channel: tls::Channel,
    host: bool,
    measure: bool,
    handshake: Duration,
    pub peer: Device,
    pub signature_pin: String,
    pub resume_view: Option<crate::preview::Mode>,
    pub sync_board: bool,
    sync_pause: bool,
    wait_for_host: bool,
    key_guard: bool,
    sync_displays: bool,
    mapping: Option<Shared>,
    pub code: String,
}

// This capability is ephemeral and never part of the saved device.
#[derive(Serialize, serde::Deserialize)]
struct Introduction {
    #[serde(flatten)]
    device: Device,
    #[serde(skip_serializing_if = "Option::is_none")]
    timing: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resume_view: Option<crate::preview::Mode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    board: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pause_input: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wait_for_host: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key_guard: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    displays: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    resume_only: Option<bool>,
}

impl Session {
    pub fn hello(stream: Arc<TcpStream>, identity: &Identity, host: bool) -> Result<Self> {
        stream.set_nodelay(true)?;
        stream.set_write_timeout(Some(Duration::from_secs(1)))?;
        let started = Instant::now();
        // Retain the long-term device identities. Each authenticated Noise
        // payload binds a fresh TLS public key to this exact pairing. No
        // device metadata or application data is sent during this phase.
        let local = tls::ephemeral()?;
        let builder = snow::Builder::new(PATTERN.parse()?)
            .prologue(PROTOCOL)?
            .local_private_key(&identity.key)?;
        let mut hs = if host {
            builder.build_responder()?
        } else {
            builder.build_initiator()?
        };
        let (mut input, mut output) = ([0; MAX], [0; MAX]);
        let mut peer_key = None;
        for step in 0..3 {
            if hs.is_my_turn() {
                let payload = if step == 0 {
                    PROTOCOL
                } else {
                    local.cert[0].as_ref()
                };
                let len = hs.write_message(payload, &mut output)?;
                frame(&stream, &output[..len])?;
            } else {
                let n = hs.read_message(receive(&stream, &mut input, IDLE)?, &mut output)?;
                if step == 0 {
                    ensure!(&output[..n] == PROTOCOL, "incompatible LAN protocol");
                } else {
                    ensure!(n == local.cert[0].len(), "invalid TLS public key length");
                    peer_key = Some(output[..n].to_vec());
                }
            }
        }
        ensure!(hs.is_handshake_finished(), "incomplete device handshake");
        let id = hex::encode(Sha256::digest(
            hs.get_remote_static().context("missing peer key")?,
        ));
        let noise: [u8; 32] = hs
            .get_handshake_hash()
            .try_into()
            .context("invalid device transcript")?;
        drop(hs);
        let channel = tls::Channel::connect(
            &stream,
            host,
            local,
            peer_key.context("missing TLS public key")?,
        )?;
        let device::Proof { fingerprint, code } =
            identity.authenticate(&channel, &stream, &noise, host)?;
        Ok(Self {
            stream,
            channel,
            host,
            measure: false,
            resume_view: None,
            sync_board: false,
            sync_pause: false,
            wait_for_host: false,
            key_guard: false,
            sync_displays: false,
            mapping: None,
            handshake: started.elapsed(),
            peer: Device {
                id,
                ..Device::default()
            },
            signature_pin: fingerprint,
            code: format!("{} {} {}", &code[..4], &code[4..8], &code[8..]),
        })
    }

    fn send(&self, msg: &impl Serialize) -> Result<()> {
        self.send_raw(&serde_json::to_vec(msg)?)
    }
    fn send_raw(&self, payload: &[u8]) -> Result<()> {
        self.channel.send(&self.stream, payload)
    }
    fn read<T: DeserializeOwned>(&self) -> Result<T> {
        let mut output = [0; MAX];
        let n = self.read_payload(&mut output)?;
        Ok(serde_json::from_slice(&output[..n])?)
    }
    fn read_payload(&self, output: &mut [u8; MAX]) -> Result<usize> {
        self.channel.receive(&self.stream, output)
    }

    // An authenticated refusal is terminal. A failed transport is retryable.
    // No local display details are shared with an uninvited peer.
    pub fn decline(&self) -> Result<()> {
        // Every receiver writes its introduction before reading our answer.
        // Closing with that frame unread can reset the socket on Windows,
        // turning a refusal into a network error. Discard just that frame
        // under the existing size and read deadline, without using its data.
        self.read_payload(&mut [0; MAX])?;
        self.send(&())
    }

    // If either side lost its pin both users must see and compare the code.
    pub fn introduce(
        &mut self,
        me: &Device,
        known: bool,
        measure: bool,
        resume_only: bool,
    ) -> Result<bool> {
        self.send(&(
            Introduction {
                device: me.clone(),
                timing: measure.then_some(true),
                resume_view: self.resume_view.filter(|_| known && me.view_invites),
                board: Some(1),
                pause_input: Some(1),
                wait_for_host: Some(1),
                key_guard: (!self.host || me.os == "Windows").then_some(1),
                displays: Some(1),
                resume_only: resume_only.then_some(true),
            },
            known,
        ))?;
        let (intro, peer_knows) = self
            .read::<Option<(Introduction, bool)>>()?
            .context("connection declined")?;
        ensure!(
            intro.resume_only != Some(true) || known && peer_knows,
            "verification required"
        );
        self.measure = measure && intro.timing == Some(true);
        self.sync_board = intro.board == Some(1);
        self.sync_displays = intro.displays == Some(1);
        self.sync_pause = self.sync_board && intro.pause_input == Some(1);
        self.wait_for_host = intro.wait_for_host == Some(1);
        self.key_guard = intro.key_guard == Some(1)
            && if self.host {
                me.os == "Windows"
            } else {
                intro.device.os == "Windows"
            };
        // A missing field on an older peer always keeps the new session private.
        self.resume_view = self.resume_view.filter(|m| {
            known
                && peer_knows
                && intro.device.view_invites
                && me.view_invites
                && intro.resume_view == Some(*m)
        });
        let mut peer = intro.device;
        ensure!(peer.valid(), "invalid display");
        peer.id.clone_from(&self.peer.id);
        peer.side.clear();
        peer.online = true;
        self.peer = peer;
        Ok(known && peer_knows)
    }

    pub fn confirm(&self, answer: &AtomicU8, stop: &AtomicBool) -> Result<()> {
        let (mut sent, mut received) = (false, false);
        let start = Instant::now();
        loop {
            ensure!(!stop.load(Ordering::Acquire), tr!(stopped));
            ensure!(start.elapsed() < Duration::from_secs(90), tr!(pair_timeout));
            match answer.load(Ordering::Acquire) {
                NO => bail!(tr!(pair_cancelled)),
                YES if !sent => {
                    self.send(&"ready")?;
                    sent = true
                }
                _ => {}
            }
            if sent && received {
                return Ok(());
            }
            self.stream
                .set_read_timeout(Some(Duration::from_millis(90)))?;
            // rustls can already have read the ready frame in the same TCP
            // read as the introduction. A socket peek alone would miss it.
            let available = if self.channel.buffered()? {
                Ok(1)
            } else {
                self.stream.peek(&mut [0; 1])
            };
            match available {
                Ok(0) => bail!(tr!(not_accepted)),
                Ok(_) if !received => {
                    ensure!(self.read::<String>()? == "ready", tr!(no_confirmation));
                    received = true
                }
                Ok(_) => bail!(tr!(invalid_pair)),
                Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {}
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// After both confirmations, only the receiver needs to describe its
    /// input area. Never send a topology to a peer that did not opt in.
    pub fn bind_displays(&mut self, router: &Shared) -> Result<Geometry> {
        if self.sync_displays {
            self.mapping = Some(router.clone());
            if self.host {
                let map: Geometry = self.read()?;
                (self.peer.w, self.peer.h) = map.size();
                return Ok(map);
            }
            let map = router.lock().geometry().clone();
            self.send(&map)?;
        }
        Ok(Geometry::single(self.peer.w, self.peer.h))
    }

    pub fn maps_displays(&self) -> bool {
        self.mapping.is_some()
    }

    fn send_display(&self, change: DisplayChange) -> Result<()> {
        ensure!(
            self.maps_displays() && self.host == matches!(change, DisplayChange::Mapped(_)),
            "unexpected display change"
        );
        let mut bytes = vec![DISPLAY];
        serde_json::to_writer(&mut bytes, &change)?;
        self.send_raw(&bytes)
    }

    fn apply_display(&self, out: &Outbox, payload: &[u8]) -> Result<()> {
        let router = self
            .mapping
            .as_ref()
            .context("display sync not negotiated")?;
        match serde_json::from_slice(payload)? {
            DisplayChange::Changed(rev, map) if self.host => {
                router.lock().remap(&self.peer.id, out, rev, map)
            }
            DisplayChange::Mapped(rev) if !self.host => out.mapped_display(rev),
            _ => bail!("unexpected display change"),
        }
    }

    fn send_board(&self, mut state: Board) -> Result<()> {
        ensure!(self.host && self.sync_board, "layout sync not negotiated");
        // 0.8 readers reject unknown board fields. Only attach pause state
        // when the receiver explicitly advertised this capability.
        state.paused &= self.sync_pause;
        if !self.maps_displays() {
            state.host_size = None;
        }
        let mut bytes = vec![BOARD];
        serde_json::to_writer(&mut bytes, &state)?;
        self.send_raw(&bytes)
    }

    pub fn run(
        &self,
        out: &Outbox,
        view: Option<&Peer>,
        incoming: Option<&Mutex<Option<Board>>>,
        mut apply: impl FnMut(Event) -> Result<()>,
    ) -> Result<SessionEnd> {
        if self.measure
            && let Some(peer) = view
            && let Some((group, suite)) = self.channel.negotiated()
        {
            peer.record_handshake(self.handshake, group, suite);
        }
        // Diagnostic sessions only, after both users have paired. One fixed
        // byte each way, carried behind input on the normal encrypted queue.
        // The clock is local to the host. Neither input nor timestamps travel
        // in these probes, and there is never more than one in flight.
        let measure = self.measure && view.is_some();
        let pending = Mutex::new(None);
        let done = AtomicBool::new(false);
        if self.key_guard {
            out.enable_key_guard();
        }
        thread::scope(|scope| {
            let clock = (measure && self.host).then(|| {
                scope.spawn(|| {
                    while !done.load(Ordering::Acquire) {
                        {
                            let mut since = pending.lock();
                            if since.is_none() {
                                *since = Some(Instant::now());
                                out.view_command(vec![1]);
                            }
                        }
                        // Avoid locking to the 1 Hz capture or OS refresh cadence.
                        thread::park_timeout(Duration::from_millis(137));
                    }
                })
            });
            scope.spawn(|| {
                while let Some(packet) = out.packet() {
                    let result = match packet {
                        Packet::Input(e) => self.send(&e).map(|()| out.activity.input(e)),
                        Packet::Guard(signal) => self.send_key_signal(signal),
                        Packet::Board(state) => self.send_board(state),
                        Packet::Display(change) => self.send_display(change),
                        Packet::Picture(bytes) => self.send_raw(&bytes).map(|()| {
                            if crate::preview::frame_tail(&bytes) {
                                out.activity.sent_frame();
                            }
                        }),
                        Packet::End(SessionEnd::HostPaused) if self.host && self.wait_for_host => {
                            self.send_raw(&[HOST_PAUSED])
                        }
                        Packet::End(_) => self.send_raw(&[GOODBYE]),
                    };
                    if result.is_err() {
                        break;
                    }
                }
                let _ = self.stream.shutdown(Shutdown::Both);
            });
            let mut buf = [0; MAX];
            let mut lease = key_guard::Lease::default();
            let result = (|| loop {
                let n = lease.receive(self, out, &mut buf, &mut apply)?;
                if !self.host && n == 1 && buf[0] == GOODBYE {
                    return Ok(SessionEnd::Disconnect);
                }
                if n == 1 && buf[0] == HOST_PAUSED {
                    ensure!(!self.host && self.wait_for_host, "unexpected host pause");
                    return Ok(SessionEnd::HostPaused);
                }
                if n > 0 && buf[0] == DISPLAY {
                    self.apply_display(out, &buf[1..n])?;
                    continue;
                }
                if n > 0 && buf[0] == BOARD {
                    ensure!(!self.host && self.sync_board, "unexpected layout");
                    let state: Board = serde_json::from_slice(&buf[1..n])?;
                    ensure!(state.offset.valid_offset(), "invalid layout offset");
                    ensure!(!state.paused || self.sync_pause, "unexpected pause state");
                    if let Some((w, h)) = state.host_size {
                        ensure!(
                            self.maps_displays()
                                && (64..=32768).contains(&w)
                                && (64..=32768).contains(&h),
                            "invalid host size"
                        );
                    }
                    *incoming.context("unexpected layout")?.lock() = Some(state);
                    continue;
                }
                if n == 1 && lease.control(self, out, buf[0])? {
                    continue;
                }
                if measure && n == 1 {
                    match (self.host, buf[0]) {
                        (false, 1) => out.view_command(vec![2]),
                        (true, 2) => {
                            let start = pending.lock().take().context("unexpected probe reply")?;
                            view.context("unexpected diagnostic")?
                                .record_rtt(start.elapsed());
                        }
                        _ => bail!("unexpected diagnostic packet"),
                    }
                    continue;
                }
                if n > 0 && buf[0] == 0 {
                    view.context("unexpected preview")?.receive(&buf[..n])?;
                    continue;
                }
                let event: Event = serde_json::from_slice(&buf[..n])?;
                if event == Event::Ping && !self.host && self.maps_displays() {
                    // Allow idle receivers to notice a display change too.
                    apply(event)?;
                } else if event != Event::Ping {
                    if self.key_guard && !self.host {
                        lease.apply(event, &mut apply)?;
                    } else {
                        apply(event)?;
                    }
                    out.activity.input(event);
                }
            })();
            out.close();
            done.store(true, Ordering::Release);
            if let Some(clock) = clock {
                clock.thread().unpark();
            }
            lease.finish(&mut apply)?;
            result
        })
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}
