//! Only active contacts inhibit handoff. A release owed to an old owner
//! must never turn into a drag or consume the next independent press.
use super::LOCAL;

#[derive(Clone, Default)]
enum Contact {
    #[default]
    Idle,
    Local,
    Remote(String),
    Cancelled,
}

#[derive(Default)]
pub(super) struct Buttons([Contact; 3]);

pub(super) enum Delivery {
    Local,
    Peer(String),
    Consume,
}

impl Buttons {
    pub(super) fn held(&self) -> bool {
        self.0
            .iter()
            .any(|c| matches!(c, Contact::Local | Contact::Remote(_)))
    }

    pub(super) fn cancel_remote(&mut self) {
        for c in &mut self.0 {
            if matches!(c, Contact::Remote(_)) {
                *c = Contact::Cancelled;
            }
        }
    }

    #[cfg(windows)]
    pub(super) fn interrupted(&mut self) {
        self.cancel_remote();
        for c in &mut self.0 {
            if matches!(c, Contact::Local) {
                *c = Contact::Idle;
            }
        }
    }

    pub(super) fn route(&mut self, button: u16, down: bool, target: &str) -> Delivery {
        if !(1..=3).contains(&button) {
            return Delivery::Local;
        }
        let contact = &mut self.0[usize::from(button - 1)];
        // Unlike a keyboard repeat, a physical mouse down starts a new
        // contact after cancellation, even if the old up never arrived.
        if down && matches!(contact, Contact::Idle | Contact::Cancelled) {
            *contact = if target == LOCAL {
                Contact::Local
            } else {
                Contact::Remote(target.to_owned())
            };
        }
        let delivery = match contact {
            Contact::Local | Contact::Idle => Delivery::Local,
            Contact::Remote(id) => Delivery::Peer(id.clone()),
            Contact::Cancelled => Delivery::Consume,
        };
        if !down {
            *contact = Contact::Idle;
        }
        delivery
    }
}
