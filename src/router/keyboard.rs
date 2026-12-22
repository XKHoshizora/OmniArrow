//! A stroke belongs to its original desktop until the physical release.
//! Focus decides where a *new* press starts. It cannot replay an old one.
use super::{Follow, LOCAL, TYPING_WINDOW};
use std::{collections::HashMap, time::Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Stroke {
    Local,
    Remote(String),
    // The receiver has already released the key. Suppress any remaining
    // typematic events and its eventual up, including across reconnects.
    Cancelled,
}

#[derive(Default)]
pub(super) struct Keyboard {
    strokes: HashMap<u16, Stroke>,
    pin_down: bool,
    home_down: bool,
    last_typing: Option<Instant>,
}

pub(super) enum Route {
    Local,
    Consume,
    Peer { id: String, repeat: bool },
    TogglePin,
    Home,
}

fn modifier(k: u16) -> bool {
    matches!(k, 29 | 42 | 54 | 56 | 97 | 100 | 125 | 126)
}

impl Keyboard {
    #[cfg(windows)]
    pub fn tracks(&self, key: u16) -> bool {
        self.strokes.contains_key(&key)
    }

    pub fn route(
        &mut self,
        key: u16,
        down: bool,
        target: &str,
        has_peers: bool,
        home: bool,
    ) -> Route {
        if key == 88 {
            // Reclaim is idempotent. Even a missing F12 up must not prevent
            // another emergency return. Swallow the matching up at home.
            if !down {
                return if std::mem::take(&mut self.home_down) {
                    Route::Consume
                } else {
                    Route::Local
                };
            }
            if !home {
                self.home_down = true;
                return Route::Home;
            }
            return if self.home_down {
                Route::Consume
            } else {
                Route::Local
            };
        }
        if key == 87 {
            if !down {
                return if std::mem::take(&mut self.pin_down) {
                    Route::Consume
                } else {
                    Route::Local
                };
            }
            if self.pin_down {
                return Route::Consume;
            }
            if !has_peers {
                return Route::Local;
            }
            self.pin_down = true;
            return Route::TogglePin;
        }
        let (stroke, repeat) = if down {
            let repeat = self.strokes.contains_key(&key);
            let owner = self.strokes.entry(key).or_insert_with(|| {
                if target == LOCAL {
                    Stroke::Local
                } else {
                    Stroke::Remote(target.into())
                }
            });
            (owner.clone(), repeat)
        } else if let Some(owner) = self.strokes.remove(&key) {
            (owner, false)
        } else {
            // Release a local key held before sharing began. Never send an
            // orphan up to a peer that did not receive its down.
            return Route::Local;
        };
        if down
            && stroke != Stroke::Cancelled
            && matches!(key,2..=15|16..=28|30..=41|43..=53|55|57|71..=83|86|96|98|111)
        {
            self.last_typing = Some(Instant::now());
        }
        match stroke {
            Stroke::Local => Route::Local,
            Stroke::Remote(id) => Route::Peer { id, repeat },
            Stroke::Cancelled => Route::Consume,
        }
    }

    pub fn cancel_remote(&mut self) {
        for stroke in self.strokes.values_mut() {
            if matches!(stroke, Stroke::Remote(_)) {
                *stroke = Stroke::Cancelled;
            }
        }
        self.clear_typing();
    }

    pub fn clear_typing(&mut self) {
        self.last_typing = None;
    }

    pub fn held(&self) -> bool {
        self.strokes.values().any(|v| *v != Stroke::Cancelled)
    }

    pub fn remote_held(&self) -> bool {
        self.strokes
            .values()
            .any(|v| matches!(v, Stroke::Remote(_)))
    }

    #[cfg(windows)]
    pub fn abandon(&mut self, code: u16) -> Option<String> {
        let slot = self.strokes.get_mut(&code)?;
        let Stroke::Remote(id) = slot else {
            return None;
        };
        let id = std::mem::take(id);
        *slot = Stroke::Cancelled;
        Some(id)
    }

    pub fn modifier_held(&self) -> bool {
        self.strokes
            .iter()
            .any(|(&k, v)| modifier(k) && *v != Stroke::Cancelled)
    }

    pub fn follow_crossing(&self, policy: Follow) -> bool {
        match policy {
            Follow::Always => true,
            Follow::Click => false,
            // A fresh crossing is a fresh decision. Merely waiting or
            // scrolling on the previous screen never moves the keyboard.
            Follow::Smart => {
                !self.held()
                    && self
                        .last_typing
                        .is_none_or(|t| t.elapsed() >= TYPING_WINDOW)
            }
        }
    }

    pub fn allow_click(&self, from: &str, to: &str) -> bool {
        // A primary click explicitly ends the previous peer's typing. A
        // real held modifier / local chord must never migrate to a new peer.
        !self.held()
            || (from != LOCAL
                && from != to
                && (to == LOCAL
                    || (!self.modifier_held()
                        && !self.strokes.values().any(|s| *s == Stroke::Local))))
    }

    #[cfg(target_os = "linux")]
    pub fn local_key(&mut self, code: u16, down: bool) {
        if !matches!(code, 87 | 88) {
            self.route(code, down, LOCAL, false, true);
        }
    }

    #[cfg(target_os = "linux")]
    pub fn ungrab(&mut self) {
        self.strokes.clear();
    }

    #[cfg(windows)]
    pub fn recover(&mut self, held: impl Iterator<Item = (u16, bool)>) {
        *self = Self::default();
        for (code, local) in held {
            match code {
                87 => self.pin_down = !local,
                88 => self.home_down = !local,
                _ => {
                    self.strokes.insert(
                        code,
                        if local {
                            Stroke::Local
                        } else {
                            Stroke::Cancelled
                        },
                    );
                }
            }
        }
    }

    #[cfg(windows)]
    pub fn clear_released_local_key(&mut self, key: u16) {
        if self.strokes.get(&key) == Some(&Stroke::Local) {
            self.strokes.remove(&key);
        }
    }

    #[cfg(test)]
    pub fn set_typing_time(&mut self, at: Option<Instant>) {
        self.last_typing = at;
    }
}
