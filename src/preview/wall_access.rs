//! Gate protected wallpaper reads before touching the file system. macOS
//! owns the actual permission. This in-memory state controls only when the
//! app may ask and prevents identical requests from concurrent subscribers.
use super::dynamic_wallpaper::Blocked;
use sha2::{Digest, Sha256};
use std::path::{Component, Path};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Stage {
    Explain,
    Requested,
    Reading,
    Allowed,
    Denied,
    NoCover,
}

#[derive(Default)]
pub(super) struct Gate {
    current: Option<([u8; 32], Stage)>,
    request: Option<(Stage, Instant)>,
    blocked: Option<Blocked>,
    pub(super) container: bool,
}

fn container(home: &Path, path: &Path) -> bool {
    [
        "Library/Containers",
        "Library/Group Containers",
        "Library/Application Scripts",
        "Library/Daemon Containers",
    ]
    .iter()
    .any(|folder| path.starts_with(home.join(folder)))
}

fn protected_folder(home: &Path, path: &Path) -> bool {
    ["Documents", "Desktop", "Downloads"]
        .iter()
        .any(|folder| path.starts_with(home.join(folder)))
        || path.starts_with("/Volumes")
        || path.starts_with("/System/Volumes/Data/Users")
}

pub(super) struct Read {
    fingerprint: [u8; 32],
    guarded: bool,
    pub blocked: Blocked,
}

impl Gate {
    pub const fn new() -> Self {
        Self {
            current: None,
            request: None,
            blocked: None,
            container: false,
        }
    }
    pub fn stage(&mut self) -> Option<Stage> {
        if self
            .request
            .is_some_and(|(_, start)| start.elapsed() >= Duration::from_secs(5))
        {
            self.cancel();
        }
        self.current.map(|(_, stage)| stage)
    }

    pub fn request(&mut self) {
        if let Some((_, state @ (Stage::Explain | Stage::Denied | Stage::NoCover))) =
            &mut self.current
        {
            self.request = Some((*state, Instant::now()));
            *state = Stage::Requested;
        }
    }

    // Never let a subscription resuming later trigger an old OS prompt.
    pub fn cancel(&mut self) {
        if let Some((previous, _)) = self.request.take()
            && let Some((_, state @ Stage::Requested)) = &mut self.current
        {
            *state = previous;
        }
    }

    pub fn begin(&mut self, home: &Path, path: &Path) -> Option<Read> {
        if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
            self.cancel();
            return None;
        }
        let key: [u8; 32] = Sha256::digest(path.as_os_str().as_encoded_bytes()).into();
        if self.current.is_some_and(|(prev, _)| prev != key) {
            *self = Self::new();
        }
        if self.current.is_none() {
            self.container = container(home, path);
            if self.container || protected_folder(home, path) {
                self.current = Some((key, Stage::Explain));
            }
        }
        if let Some(stage) = self.stage() {
            if !matches!(stage, Stage::Requested | Stage::Allowed) {
                return None;
            }
            if stage == Stage::Requested {
                self.blocked = None;
            }
            self.request = None;
            self.current = Some((key, Stage::Reading));
        }
        Some(Read {
            fingerprint: key,
            guarded: self.current.is_some(),
            blocked: self.blocked.unwrap_or_default(),
        })
    }

    pub fn finish(&mut self, read: Read, status: Stage) {
        debug_assert!(matches!(
            status,
            Stage::Allowed | Stage::Denied | Stage::NoCover
        ));
        if self.current.is_some_and(|(key, _)| key != read.fingerprint) {
            return;
        }
        if status == Stage::Denied || read.guarded {
            self.current = Some((read.fingerprint, status));
            self.blocked = Some(read.blocked);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_regular_folder_does_not_inherit_the_provider_prompt_policy() {
        let home = Path::new("/Users/sample");
        let mut gate = Gate::new();
        assert!(
            gate.begin(home, &home.join("Library/Containers/Provider/wall.jpeg"))
                .is_none()
        );
        assert!(gate.container);
        assert!(
            gate.begin(home, &home.join("Documents/photo.png"))
                .is_none()
        );
        assert!(!gate.container);
        assert_eq!(gate.stage(), Some(Stage::Explain));
        gate.request();
        assert!(
            gate.begin(home, &home.join("Documents/photo.png"))
                .is_some()
        );
    }
    #[test]
    fn pending_prompt_expires_or_is_cancelled_and_empty_cover_is_not_success() {
        let home = Path::new("/Users/sample");
        let poster = home.join("Library/Containers/Provider/Data/wall.jpeg");
        let mut gate = Gate::new();
        assert!(gate.begin(home, &poster).is_none());
        gate.request();
        gate.cancel();
        assert!(gate.begin(home, &poster).is_none());
        assert_eq!(gate.stage(), Some(Stage::Explain));
        gate.request();
        let read = gate.begin(home, &poster).unwrap();
        gate.finish(read, Stage::Denied);
        gate.request();
        gate.request.as_mut().unwrap().1 -= Duration::from_secs(6);
        assert!(gate.begin(home, &poster).is_none());
        assert_eq!(gate.stage(), Some(Stage::Denied));
        gate.request();
        let read = gate.begin(home, &poster).unwrap();
        gate.finish(read, Stage::NoCover);
        assert_eq!(gate.stage(), Some(Stage::NoCover));
        assert!(gate.begin(home, &poster).is_none());
        gate.request();
        assert!(gate.begin(home, &poster).is_some());
    }

    #[test]
    fn protected_reads_require_an_explicit_request_and_never_loop_after_denial() {
        let home = Path::new("/Users/sample");
        let poster = home.join("Library/Containers/Provider/Data/wall.jpeg");
        let next = home.join("Library/Group Containers/Provider/Data/other.jpeg");
        let mut gate = Gate::new();
        gate.request();
        assert!(gate.begin(home, &poster).is_none());
        assert_eq!(gate.stage(), Some(Stage::Explain));
        gate.request();
        let read = gate.begin(home, &poster).unwrap();
        assert_eq!(gate.stage(), Some(Stage::Reading));
        assert!(gate.begin(home, &poster).is_none());
        gate.finish(read, Stage::Denied);
        for _ in 0..40 {
            assert!(gate.begin(home, &poster).is_none());
            assert_eq!(gate.stage(), Some(Stage::Denied));
        }
        gate.request();
        let read = gate.begin(home, &poster).unwrap();
        gate.finish(read, Stage::Allowed);
        assert_eq!(gate.stage(), Some(Stage::Allowed));
        let stale = gate.begin(home, &poster).unwrap();
        assert!(gate.begin(home, &next).is_none());
        gate.finish(stale, Stage::Allowed);
        assert_eq!(gate.stage(), Some(Stage::Explain));
        assert!(gate.begin(home, &next).is_none());
    }

    #[test]
    fn ordinary_wallpaper_needs_no_prompt_and_os_denial_stops_retries() {
        let home = Path::new("/Users/sample");
        let mut gate = Gate::default();
        let standard = Path::new("/System/Library/Desktop Pictures/wall.heic");
        let token = gate.begin(home, standard).unwrap();
        assert_eq!(gate.stage(), None);
        gate.finish(token, Stage::Denied);
        assert!(gate.begin(home, standard).is_none());
        assert_eq!(gate.stage(), Some(Stage::Denied));
        assert!(
            gate.begin(home, Path::new("../Documents/private"))
                .is_none()
        );
        assert!(
            gate.begin(home, &home.join("Documents/wallpaper.jpeg"))
                .is_none()
        );
        assert_eq!(gate.stage(), Some(Stage::Explain));
    }
}
