//! One frontend, one NSIS transaction. The private extraction directory lives
//! until the UI process exits. No application profile or IPC server is used.
use super::*;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows_sys::Win32::{
    Foundation::WAIT_TIMEOUT,
    System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
};

pub(super) struct Session {
    parent: OwnedHandle,
    scratch: PathBuf,
}

impl Session {
    pub(super) fn connect(pid: String) -> Result<Self> {
        // SAFETY: the caller can only wait for this process, never control it.
        let raw = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid.parse()?) };
        anyhow::ensure!(!raw.is_null(), "Setup has exited");
        // SAFETY: OpenProcess returned a new, non-null process handle.
        let parent = unsafe { OwnedHandle::from_raw_handle(raw) };
        Ok(Self {
            parent,
            scratch: std::env::current_exe()?
                .parent()
                .context("setup folder")?
                .to_owned(),
        })
    }

    pub(super) fn alive(&self) -> bool {
        // SAFETY: self owns this handle throughout the non-blocking wait.
        unsafe { WaitForSingleObject(self.parent.as_raw_handle(), 0) == WAIT_TIMEOUT }
    }

    pub(super) fn confirm(&self, flags: i32) -> Result<()> {
        use std::io::Write;
        let mut file = tempfile::NamedTempFile::new_in(&self.scratch)?;
        write!(file, "{flags}")?;
        // The bootstrapper must never see a partial choice or a stale retry.
        file.persist_noclobber(self.scratch.join("choice"))?;
        Ok(())
    }

    pub(super) fn pending(&self) -> Option<Page> {
        next_page(&self.scratch)
    }
}

fn next_page(dir: &Path) -> Option<Page> {
    for (name, page) in [
        ("busy", Page::Busy),
        ("failed", Page::Failed),
        ("conflict", Page::Conflict),
        ("ready", Page::Ready),
        ("updated", Page::Updated),
        ("removed", Page::Removed),
    ] {
        let marker = dir.join(format!("{name}.stage"));
        // Consume exactly once, after the writer closes the marker. In
        // particular, "busy" can be requested again after another retry.
        if marker.is_file() && std::fs::remove_file(marker).is_ok() {
            return Some(page);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_busy_does_not_finish_or_replay_a_previous_attempt() {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        std::fs::write(dir.join("destination.txt"), b"test").unwrap();
        for stage in ["busy", "busy", "removed"] {
            assert!(next_page(dir).is_none());
            std::fs::write(dir.join(format!("{stage}.stage")), b"").unwrap();
            let page = next_page(dir).unwrap();
            assert!(
                page == if stage == "busy" {
                    Page::Busy
                } else {
                    Page::Removed
                }
            );
        }
        assert!(next_page(dir).is_none());
        assert!(dir.join("destination.txt").exists());
    }
}
