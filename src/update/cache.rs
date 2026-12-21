//! Durable local receipts. Only inspect the active profile's updates folder.
//! Never enumerate an install directory, the OS temp directory or Downloads.
use super::*;
use std::{
    fs::{self, File},
    io::{ErrorKind, Write},
    path::Path,
};

#[cfg(target_os = "linux")]
pub(super) mod debian;
#[cfg(test)]
mod tests;

const STAGE: &str = ".omniarrow-stage-";
const OWNER: &str = ".omniarrow-owner";
const DAY: Duration = Duration::from_secs(86_400);
#[cfg(any(windows, test))]
const PREVIOUS: &str = ".omniarrow-previous-";

fn plain(path: &Path) -> Result<fs::Metadata> {
    let meta = fs::symlink_metadata(path)?;
    ensure!(!meta.is_symlink(), "unexpected link");
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        ensure!(
            meta.file_attributes() & 0x400 == 0,
            "unexpected reparse point"
        );
    }
    Ok(meta)
}

fn regular(path: &Path, limit: u64) -> Result<fs::Metadata> {
    let m = plain(path)?;
    ensure!(m.is_file() && m.len() <= limit, "unexpected cache item");
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(m.nlink() == 1, "shared cache file");
    }
    Ok(m)
}

fn folder(dir: &Path, create: bool) -> Result<PathBuf> {
    ensure!(plain(dir)?.is_dir(), "invalid profile");
    let path = dir.join("updates");
    if create {
        let options = fs::DirBuilder::new();
        #[cfg(unix)]
        let options = {
            use std::os::unix::fs::DirBuilderExt;
            let mut private = options;
            private.mode(0o700);
            private
        };
        if let Err(error) = options.create(&path)
            && error.kind() != ErrorKind::AlreadyExists
        {
            return Err(error.into());
        }
    }
    ensure!(plain(&path)?.is_dir(), "invalid updates folder");
    Ok(path)
}

// An install on another drive or a portable copy using the same profile
// cannot consume a receipt issued for this program's original location.
fn binding(exe: &Path, name: &str) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(exe.as_os_str().as_encoded_bytes());
    hash.update([0]);
    hash.update(name);
    hash.finalize().into()
}

fn create_record(path: &Path, body: &[u8]) -> Result<File> {
    let mut file = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .open(path)?;
    file.try_lock()?;
    file.write_all(body)?;
    file.sync_all()?;
    Ok(file)
}

fn read_record(path: &Path) -> Result<(File, Vec<u8>)> {
    regular(path, MAX_MANIFEST)?;
    let file = File::options().read(true).write(true).open(path)?;
    file.try_lock()?;
    let mut data = Vec::new();
    (&file).take(MAX_MANIFEST + 1).read_to_end(&mut data)?;
    ensure!(data.len() as u64 <= MAX_MANIFEST, "invalid receipt");
    Ok((file, data))
}

fn expired(file: &File, age: Duration) -> bool {
    file.metadata()
        .and_then(|m| m.modified())
        .is_ok_and(|modified| modified.elapsed().is_ok_and(|elapsed| elapsed >= age))
}

pub(super) struct Stage {
    temp: Option<tempfile::TempDir>,
    record: PathBuf,
    lease: Option<File>,
    tag: [u8; 32],
    pub(super) cleanup: Cleanup,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Cleanup {
    Payload,
    Preserve,
    Installed,
}

impl Stage {
    pub(super) fn new(dir: &Path, exe: &Path, parent: &Path) -> Result<Self> {
        let cache = folder(dir, true)?;
        let temp = tempfile::Builder::new()
            .prefix(STAGE)
            .rand_bytes(16)
            .tempdir_in(parent)?;
        let name = temp
            .path()
            .file_name()
            .and_then(|s| s.to_str())
            .context("stage name")?;
        let record = cache.join(name);
        let tag = binding(exe, name);
        fs::write(temp.path().join(OWNER), tag)?;
        let lease = create_record(&record, &tag)?;
        Ok(Self {
            temp: Some(temp),
            record,
            lease: Some(lease),
            tag,
            cleanup: Cleanup::Payload,
        })
    }

    pub(super) fn path(&self) -> &Path {
        self.temp.as_ref().unwrap().path()
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let Some(temp) = self.temp.take() else { return };
        // Keep ownership evidence until every recognised payload is gone.
        // A locked executable can otherwise strand a half-deleted directory
        // with no marker for the next launch to verify.
        let path = temp.keep();
        if self.cleanup != Cleanup::Preserve && remove_stage(&path, self.tag, self.cleanup).is_ok()
        {
            self.lease.take();
            let _ = fs::remove_file(&self.record);
        }
    }
}

fn stage_name(name: &str) -> bool {
    name.strip_prefix(STAGE).is_some_and(|suffix| {
        suffix.len() == 16 && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}

// Interrupted unpacking can leave part of the signed macOS bundle. Accept
// only the files from package_macos.py, and never touch previous(.app).
#[cfg(any(target_os = "macos", test))]
fn mac_entry(relative: &str, directory: bool) -> bool {
    let Some(rest) = relative.strip_prefix("expanded/Omni Arrow.app/Contents/") else {
        return directory
            && matches!(
                relative,
                "expanded" | "expanded/Omni Arrow.app" | "expanded/Omni Arrow.app/Contents"
            );
    };
    if directory && matches!(rest, "MacOS" | "Resources" | "_CodeSignature") {
        return true;
    }
    if !directory
        && matches!(
            rest,
            "MacOS/omniarrow"
                | "Info.plist"
                | "_CodeSignature/CodeResources"
                | "Resources/OmniArrow.icns"
                | "Resources/LICENSE.txt"
                | "Resources/THIRD-PARTY-NOTICES.txt"
        )
    {
        return true;
    }
    ["en", "ja", "zh-Hans"].iter().any(|locale| {
        let folder = format!("Resources/{locale}.lproj");
        if directory {
            rest == folder
        } else {
            rest == format!("{folder}/InfoPlist.strings")
                || rest == format!("{folder}/Getting Started.md")
        }
    })
}

fn collect(
    stage: &Path,
    parent: &Path,
    plan: &mut Vec<(PathBuf, bool)>,
    cleanup: Cleanup,
) -> Result<()> {
    for child in fs::read_dir(parent)? {
        let path = child?.path();
        let relative = path
            .strip_prefix(stage)?
            .to_str()
            .context("unexpected filename")?;
        if relative == OWNER {
            continue;
        }
        let is_dir = plain(&path)?.is_dir();
        #[cfg(target_os = "macos")]
        let allowed = (!is_dir && relative == "payload.zip")
            || mac_entry(relative, is_dir)
            || (cleanup == Cleanup::Installed
                && (relative == "previous.app" && is_dir
                    || relative.strip_prefix("previous.app/").is_some_and(|rest| {
                        mac_entry(&format!("expanded/Omni Arrow.app/{rest}"), is_dir)
                    })));
        #[cfg(not(target_os = "macos"))]
        let allowed = !is_dir
            && if cfg!(windows) {
                relative == "omniarrow.exe"
            } else {
                relative == "omniarrow" || (cleanup == Cleanup::Installed && relative == "previous")
            };
        ensure!(allowed, "unknown stage entry or rollback still present");
        if is_dir {
            collect(stage, &path, plan, cleanup)?;
        } else {
            regular(&path, MAX_PACKAGE)?;
        }
        plan.push((path, is_dir));
    }
    Ok(())
}

fn remove_stage(stage: &Path, tag: [u8; 32], cleanup: Cleanup) -> Result<()> {
    ensure!(
        plain(stage)?.is_dir() && cleanup != Cleanup::Preserve,
        "invalid stage"
    );
    let owner = stage.join(OWNER);
    regular(&owner, 32)?;
    ensure!(fs::read(&owner)? == tag, "stage owner changed");
    let mut plan = Vec::new();
    collect(stage, stage, &mut plan, cleanup)?;
    for (path, is_dir) in plan {
        if is_dir {
            fs::remove_dir(path)?;
        } else {
            fs::remove_file(path)?;
        }
    }
    fs::remove_file(owner)?;
    fs::remove_dir(stage)?;
    Ok(())
}

fn reclaim_stage(parent: &Path, exe: &Path, record: &Path, name: &str) -> Result<()> {
    ensure!(stage_name(name) && plain(parent)?.is_dir(), "invalid stage");
    let (lease, data) = read_record(record)?;
    let tag = binding(exe, name);
    ensure!(
        data == tag && expired(&lease, DAY),
        "unrelated or recent stage"
    );
    let stage = parent.join(name);
    match fs::symlink_metadata(&stage) {
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        _ => remove_stage(&stage, tag, Cleanup::Payload)?,
    }
    drop(lease);
    fs::remove_file(record)?;
    Ok(())
}

#[cfg(any(windows, test))]
fn image_hash(path: &Path) -> Result<String> {
    regular(path, MAX_PACKAGE)?;
    let mut hasher = Sha256::new();
    let len = std::io::copy(&mut File::open(path)?.take(MAX_PACKAGE + 1), &mut hasher)?;
    ensure!((1..=MAX_PACKAGE).contains(&len), "invalid program size");
    Ok(hex::encode(hasher.finalize()))
}

#[cfg(any(windows, test))]
pub(super) fn remember_previous(dir: &Path, exe: &Path, digest: &str) -> Result<()> {
    let previous = install::previous_path(exe, digest)?;
    // The old process, or a scanner, can still deny read access. Persist
    // the handoff first. Only the background worker may retire a file, and
    // only after reading and verifying both images.
    regular(&previous, MAX_PACKAGE)?;
    let name = format!("{PREVIOUS}{digest}");
    let mut body = binding(exe, &name).to_vec();
    body.extend_from_slice(image_hash(exe)?.as_bytes());
    create_record(&folder(dir, true)?.join(name), &body)?;
    Ok(())
}

#[cfg(any(windows, test))]
fn retire_previous(exe: &Path, record: &Path, name: &str) -> Result<()> {
    let digest = name.strip_prefix(PREVIOUS).context("invalid backup")?;
    let previous = install::previous_path(exe, digest)?;
    let (lease, data) = read_record(record)?;
    ensure!(data.starts_with(&binding(exe, name)), "unrelated install");
    if previous.try_exists()? {
        let current = image_hash(exe)?;
        ensure!(
            current != digest && &data[32..] == current.as_bytes(),
            "replacement changed"
        );
        ensure!(image_hash(&previous)? == digest, "backup changed");
        fs::remove_file(previous)?;
    }
    drop(lease);
    fs::remove_file(record)?;
    Ok(())
}

pub(super) fn sweep(dir: &Path, exe: &Path) -> Result<()> {
    let cache = folder(dir, false)?;
    #[cfg(target_os = "macos")]
    let current = install::mac_bundle(exe)?;
    #[cfg(not(target_os = "macos"))]
    let current = exe;
    let parent = current.parent().context("install location")?;
    #[cfg(target_os = "linux")]
    let target = Target::current();
    for item in fs::read_dir(&cache)?.flatten() {
        let Ok(name) = item.file_name().into_string() else {
            continue;
        };
        if stage_name(&name) {
            let _ = reclaim_stage(parent, exe, &item.path(), &name);
        }
        #[cfg(windows)]
        if name.starts_with(PREVIOUS) {
            for delay in [0, 150, 600] {
                std::thread::sleep(Duration::from_millis(delay));
                match retire_previous(exe, &item.path(), &name) {
                    Ok(()) => break,
                    Err(e)
                        if e.downcast_ref::<std::io::Error>().is_some_and(|e| {
                            matches!(
                                e.kind(),
                                ErrorKind::PermissionDenied | ErrorKind::WouldBlock
                            ) || e.raw_os_error() == Some(32)
                        }) => {}
                    Err(_) => break,
                }
            }
        }
        #[cfg(target_os = "linux")]
        if name.ends_with(".deb.receipt")
            && let Some(t @ Target::Deb(_)) = target
        {
            let _ = debian::reclaim(&item.path(), t, CURRENT, PIN);
        }
    }
    Ok(())
}
