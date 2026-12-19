//! One process per settings directory. A second desktop launch asks the
//! running process to restore its native window.
use anyhow::{Context, Result, bail};
use std::{
    fs::{self, File, TryLockError},
    io::ErrorKind,
    path::{Path, PathBuf},
};

pub struct Instance {
    _lock: File,
    request: PathBuf,
}

impl Instance {
    pub fn acquire(dir: &Path, interactive: bool) -> Result<Option<Self>> {
        fs::create_dir_all(dir).context(tr!(no_settings))?;
        let lock = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("instance.lock"))?;
        let request = dir.join("reopen.request");
        match lock.try_lock() {
            Ok(()) => {
                let this = Self {
                    _lock: lock,
                    request,
                };
                this.take_request();
                Ok(Some(this))
            }
            Err(TryLockError::WouldBlock) if interactive => {
                match File::create_new(request) {
                    Ok(_) => {}
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(e.into()),
                }
                Ok(None)
            }
            Err(TryLockError::WouldBlock) => bail!(tr!(running)),
            Err(TryLockError::Error(e)) => Err(e.into()),
        }
    }

    pub fn take_request(&self) -> bool {
        self.request.try_exists().unwrap_or(false) && fs::remove_file(&self.request).is_ok()
    }
}

#[test]
fn desktop_relaunch_requests_the_existing_window_once() {
    let dir = tempfile::tempdir().unwrap();
    let acquire = |enabled| Instance::acquire(dir.path(), enabled);
    let primary = acquire(true).unwrap().unwrap();
    assert!(acquire(false).is_err());
    assert!(!primary.take_request());
    assert!(acquire(true).unwrap().is_none());
    assert!(acquire(true).unwrap().is_none());
    assert!(primary.take_request());
    assert!(!primary.take_request());
    drop(primary);
    assert!(acquire(false).unwrap().is_some());
}
