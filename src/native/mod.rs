use crate::router::{Device, Event, Shared};
use anyhow::{Result, ensure};
use std::{collections::BTreeSet, sync::atomic::AtomicBool};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(all(test, target_os = "linux"))]
pub(crate) use linux::open_display;
#[cfg(target_os = "linux")]
pub use linux::{OS, open};
#[cfg(all(test, windows))]
pub(crate) mod test_desktop;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{OS, open};
#[cfg(windows)]
pub(crate) use windows::{input_component, running_elevated};
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{OS, open};

pub trait Desktop: Send {
    fn size(&self) -> (i32, i32);
    fn capture(&mut self, r: Shared, stop: &AtomicBool, ready: &dyn Fn()) -> Result<()>;
    fn prepare_receiver(&mut self) -> Result<()> {
        Ok(())
    }
    // Only while this computer is sharing and the pointer belongs elsewhere.
    // Implementations must yield to physical input and restore on teardown.
    fn park_cursor(&mut self) {}
    fn restore_cursor(&mut self) {}
    fn inject(&mut self, e: Event) -> Result<()>;
}

pub struct Receiver<'a> {
    desktop: &'a mut dyn Desktop,
    keys: BTreeSet<u16>,
    buttons: BTreeSet<u16>,
    local: &'a Device,
}
impl<'a> Receiver<'a> {
    pub fn new(desktop: &'a mut dyn Desktop, local: &'a Device) -> Self {
        // The authenticated session starts with the host owning the pointer.
        desktop.park_cursor();
        Self {
            desktop,
            local,
            keys: BTreeSet::new(),
            buttons: BTreeSet::new(),
        }
    }
    pub fn apply(&mut self, e: Event) -> Result<()> {
        ensure!(e.valid(self.local), "invalid event");
        match e {
            Event::Key(k, down) | Event::Button(k, down) => {
                let set = if matches!(e, Event::Key(..)) {
                    &mut self.keys
                } else {
                    &mut self.buttons
                };
                if down {
                    set.insert(k);
                } else if !set.contains(&k) {
                    return Ok(());
                }
                self.desktop.inject(e)?;
                if !down {
                    set.remove(&k);
                }
                Ok(())
            }
            Event::ReleaseKeys => self.release(false),
            Event::ReleaseMouse => {
                self.release(true)?;
                self.desktop.park_cursor();
                Ok(())
            }
            Event::Ping => Ok(()),
            _ => self.desktop.inject(e),
        }
    }
    pub fn release_held(&mut self) -> Result<()> {
        let buttons = self.release(true);
        self.release(false).and(buttons)
    }
    fn release(&mut self, mouse: bool) -> Result<()> {
        let held = if mouse { &self.buttons } else { &self.keys };
        let mut result = Ok(());
        for k in held.clone() {
            let up = if mouse {
                Event::Button(k, false)
            } else {
                Event::Key(k, false)
            };
            if let Err(err) = self.apply(up) {
                result = Err(err)
            }
        }
        result
    }
}
impl Drop for Receiver<'_> {
    fn drop(&mut self) {
        // Disconnecting releases held inputs without parking the local cursor.
        let _ = self.release(true);
        let _ = self.release(false);
        // The same desktop can live across several sessions while waiting
        // for a trusted host. Hand the pointer back before that wait begins.
        self.desktop.restore_cursor();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq)]
    enum Action {
        Input(Event),
        Park,
        Restore,
    }
    #[derive(Default)]
    struct Screen(Vec<Action>);
    impl Desktop for Screen {
        fn size(&self) -> (i32, i32) {
            (1440, 900)
        }
        fn capture(&mut self, _: Shared, _: &AtomicBool, _: &dyn Fn()) -> Result<()> {
            unreachable!()
        }
        fn park_cursor(&mut self) {
            self.0.push(Action::Park)
        }
        fn restore_cursor(&mut self) {
            self.0.push(Action::Restore)
        }
        fn inject(&mut self, event: Event) -> Result<()> {
            self.0.push(Action::Input(event));
            Ok(())
        }
    }

    #[test]
    fn pointer_departure_and_disconnect_are_distinct() {
        use Action::*;
        use Event::*;
        let mut screen = Screen::default();
        let local = Device {
            w: 1440,
            h: 900,
            ..Default::default()
        };
        {
            let mut rx = Receiver::new(&mut screen, &local);
            for e in [
                Move(120, 70),
                Button(1, true),
                ReleaseMouse,
                Key(18, true),
                Key(18, false),
                ReleaseKeys,
                Move(280, 100),
                Button(1, true),
                Key(18, true),
            ] {
                rx.apply(e).unwrap();
            }
        }
        assert_eq!(
            screen.0,
            [
                Park,
                Input(Move(120, 70)),
                Input(Button(1, true)),
                Input(Button(1, false)),
                Park,
                Input(Key(18, true)),
                Input(Key(18, false)),
                Input(Move(280, 100)),
                Input(Button(1, true)),
                Input(Key(18, true)),
                Input(Button(1, false)),
                Input(Key(18, false)),
                Restore,
            ]
        );
    }
}
