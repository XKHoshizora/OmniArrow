//! A confirmed hold lasts only as long as the source keyboard pump.
//! Screen traffic, motion and ordinary pings cannot keep a key pressed.
//! All control bytes are inside the already authenticated peer session.
use super::{Event, Instant, KEY_LEASE, KeySignal, MAX, Outbox, Result, Session, ensure, tls};
use std::collections::BTreeSet;

const PULSE: u8 = 6;
const EXPIRED: u8 = 7;
const READY: u8 = 8;

#[derive(Default)]
pub(super) struct Lease {
    held: BTreeSet<u16>,
    deadline: Option<Instant>,
    waiting: bool,
}

impl Lease {
    fn release(&mut self, apply: &mut impl FnMut(Event) -> Result<()>) -> Result<()> {
        if !self.held.is_empty() {
            self.held.clear();
            self.deadline = None;
            apply(Event::ReleaseKeys)?;
        }
        Ok(())
    }

    pub(super) fn finish(&mut self, apply: &mut impl FnMut(Event) -> Result<()>) -> Result<()> {
        // Drop held keys before joining a possibly blocked socket writer.
        self.release(apply)
    }

    fn expire(&mut self, out: &Outbox, apply: &mut impl FnMut(Event) -> Result<()>) -> Result<()> {
        self.release(apply)?;
        self.waiting = true;
        out.expire_keys();
        Ok(())
    }

    pub(super) fn receive(
        &mut self,
        session: &Session,
        out: &Outbox,
        buf: &mut [u8; MAX],
        apply: &mut impl FnMut(Event) -> Result<()>,
    ) -> Result<usize> {
        let Some(at) = self.deadline else {
            return session.read_payload(buf);
        };
        let mut wake = || self.expire(out, apply);
        session.channel.receive_until(
            &session.stream,
            buf,
            Some(tls::Alarm {
                at,
                wake: &mut wake,
            }),
        )
    }

    pub(super) fn apply(
        &mut self,
        event: Event,
        mut apply: impl FnMut(Event) -> Result<()>,
    ) -> Result<()> {
        if self.waiting && matches!(event, Event::Key(..)) {
            return Ok(());
        }
        match event {
            Event::Key(k, true) => {
                if self.held.is_empty() {
                    self.deadline = Some(Instant::now() + KEY_LEASE);
                }
                self.held.insert(k);
            }
            Event::Key(k, false) => {
                self.held.remove(&k);
                if self.held.is_empty() {
                    self.deadline = None;
                }
            }
            Event::ReleaseKeys => {
                self.held.clear();
                self.deadline = None;
            }
            _ => {}
        }
        apply(event)
    }

    pub(super) fn control(&mut self, session: &Session, out: &Outbox, code: u8) -> Result<bool> {
        if !matches!(code, PULSE | EXPIRED | READY) {
            return Ok(false);
        }
        ensure!(
            session.key_guard && session.host == (code == EXPIRED),
            "unexpected keyboard control"
        );
        match code {
            PULSE if self.deadline.is_some() => self.deadline = Some(Instant::now() + KEY_LEASE),
            EXPIRED => out.reset_keys(),
            READY => {
                ensure!(self.waiting, "unexpected keyboard resumption");
                self.waiting = false;
            }
            _ => {}
        }
        Ok(true)
    }
}

impl Session {
    pub(super) fn send_key_signal(&self, signal: KeySignal) -> Result<()> {
        ensure!(
            self.key_guard && self.host == (signal != KeySignal::Expired),
            "unexpected keyboard control"
        );
        self.send_raw(&[match signal {
            KeySignal::Pulse => PULSE,
            KeySignal::Expired => EXPIRED,
            KeySignal::Ready => READY,
        }])
    }
}
