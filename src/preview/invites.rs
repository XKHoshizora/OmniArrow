//! One proposal per authenticated connection. A reply can only complete the
//! exact proposal already confirmed locally. Receiving a request never grants.
use super::*;
use std::time::Instant;
pub(super) const COMMAND: u8 = 6;
const ASK: u8 = 1;
const YES: u8 = 2;
const NO: u8 = 3;
const END: u8 = 4;
const TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invite {
    pub id: u64,
    pub mode: Mode,
    pub mutual: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Exchange {
    #[default]
    Idle,
    Outgoing(Invite),
    Incoming(Invite),
    Active(Invite),
}
impl Exchange {
    pub fn invite(self) -> Option<Invite> {
        match self {
            Self::Idle => None,
            Self::Incoming(v) | Self::Outgoing(v) | Self::Active(v) => Some(v),
        }
    }
    pub(super) fn pending(self) -> bool {
        matches!(self, Self::Incoming(_) | Self::Outgoing(_))
    }
}

impl Peer {
    /// Both endpoints opted into this exact mode during authenticated introduction.
    /// A fresh session owns its own view. Nothing can reinstate it after END.
    pub(crate) fn resume_mutual(self: &Arc<Self>, mode: Mode) {
        let mut s = self.state.lock();
        if self.session == 0
            || !self.device.view_invites
            || mode == Mode::Static
            || s.closed
            || s.exchange != Exchange::Idle
        {
            return;
        }
        s.exchange = Exchange::Active(Invite {
            id: 0,
            mode,
            mutual: true,
        });
        s.selected = mode;
        self.permit(&mut s, mode);
    }
    fn signal(&self, action: u8, v: Invite) {
        if let Some(out) = self.out.upgrade() {
            let mut bytes = vec![0, 0, 0, COMMAND, action, v.mode as u8, u8::from(v.mutual)];
            bytes.extend(v.id.to_le_bytes());
            out.view_command(bytes);
        }
    }

    fn reset_view(&self, s: &mut State, message: Option<&'static str>) {
        // Cancel any capture in flight, drop the partial frame and replace the
        // outbox contents. Mouse and keyboard traffic are independent.
        s.exchange = Exchange::Idle;
        s.message = message;
        s.deadline = None;
        s.generation += 1;
        s.worker = 0;
        s.cover = None;
        s.grant = Mode::Static;
        s.selected = Mode::Static;
        s.demand = Mode::Static;
        s.requested = Mode::Static;
        s.offered = Mode::Static;
        s.last_request = None;
        s.local_issue = ACK;
        s.sent_preview = None;
        s.sent = None;
        s.checked = None;
        s.clear();
        self.queue(s, ACK, None);
    }

    pub(super) fn expire(&self, s: &mut State) {
        if s.deadline.is_some_and(|t| Instant::now() >= t)
            && let Some(v) = s.exchange.invite()
        {
            self.reset_view(s, Some(tr!(view_timeout)));
            self.signal(END, v);
        }
    }

    pub fn request(self: &Arc<Self>, mode: Mode, mutual: bool) -> bool {
        if self.session == 0 || !self.device.view_invites || mode == Mode::Static {
            return false;
        }
        let Ok(id) = getrandom::u64() else {
            return false;
        };
        let v = Invite { id, mode, mutual };
        let mut s = self.state.lock();
        self.expire(&mut s);
        if s.closed || s.exchange.pending() {
            return false;
        }
        if let Some(previous) = s.exchange.invite() {
            self.signal(END, previous);
        }
        self.reset_view(&mut s, None);
        s.exchange = Exchange::Outgoing(v);
        s.deadline = Some(Instant::now() + TIMEOUT);
        // Only a local confirmation can set this grant. While pending it is
        // dormant, even if the other machine has already requested this mode.
        if mutual {
            self.permit(&mut s, mode);
        }
        self.signal(ASK, v);
        true
    }

    pub fn respond(self: &Arc<Self>, v: Invite, accept: bool) -> bool {
        let mut s = self.state.lock();
        self.expire(&mut s);
        if s.closed || s.exchange != Exchange::Incoming(v) {
            return false;
        }
        self.reset_view(&mut s, None);
        if accept {
            s.exchange = Exchange::Active(v);
            if v.mutual {
                s.selected = v.mode;
            }
            self.permit(&mut s, v.mode);
            self.signal(YES, v);
        } else {
            self.signal(NO, v);
        }
        true
    }

    pub(super) fn revoke_invite(&self, s: &mut State) -> bool {
        let Some(v) = s.exchange.invite() else {
            return false;
        };
        if s.grant == Mode::Static {
            return false;
        }
        self.reset_view(s, None);
        self.signal(END, v);
        true
    }

    pub fn end_view(&self, expected: Invite) {
        let mut s = self.state.lock();
        if !s.closed && s.exchange.invite() == Some(expected) {
            self.reset_view(&mut s, None);
            self.signal(END, expected);
        }
    }

    pub(super) fn receive_command(&self, data: &[u8]) -> Result<()> {
        ensure!(
            self.session != 0
                && self.device.view_invites
                && data.len() == 15
                && data[1..3] == [0, 0],
            "invalid view request"
        );
        let mode = Mode::parse(data[5])?;
        ensure!(mode != Mode::Static && data[6] < 2, "invalid view scope");
        let v = Invite {
            id: u64::from_le_bytes(data[7..].try_into()?),
            mode,
            mutual: data[6] == 1,
        };
        let mut s = self.state.lock();
        if s.closed {
            return Ok(());
        }
        self.expire(&mut s);
        match data[4] {
            ASK if s.exchange == Exchange::Idle => {
                s.exchange = Exchange::Incoming(v);
                s.message = None;
                s.deadline = Some(Instant::now() + TIMEOUT);
            }
            ASK if s.exchange != Exchange::Incoming(v) => self.signal(NO, v),
            YES if s.exchange == Exchange::Outgoing(v) => {
                s.exchange = Exchange::Active(v);
                s.deadline = None;
                s.selected = mode;
            }
            NO if s.exchange == Exchange::Outgoing(v) => {
                self.reset_view(&mut s, Some(tr!(view_declined)))
            }
            END if s.exchange.invite() == Some(v) => self.reset_view(&mut s, Some(tr!(view_ended))),
            ASK..=END => {}
            _ => anyhow::bail!("invalid view command"),
        }
        Ok(())
    }

    // Show the actual outgoing thumbnail on our own card while sharing. It
    // never triggers another capture or grants access to a second peer.
    pub fn mirror(&self) -> Option<(Arc<Frame>, Mode)> {
        let s = self.state.lock();
        if !s.wanted() || !recent(s.checked, LEASE) {
            return None;
        }
        Some((s.sent_preview.clone()?, s.grant))
    }
}
