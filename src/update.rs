//! Desktop-only updater. The LAN command interface cannot fetch or install
//! code. GitHub transports bytes, an independently pinned key authorises them.
mod cache;
mod install;

/// Only the initialized desktop starts maintenance. A version probe, test
/// console or failed startup must never retire a rollback image.
pub fn desktop_ready(dir: &std::path::Path) {
    let dir = dir.to_owned();
    let _ = std::thread::Builder::new()
        .name("update-cleanup".into())
        .spawn(move || {
            if let Ok(exe) = std::env::current_exe().and_then(|p| p.canonicalize()) {
                let _ = cache::sweep(&dir, &exe);
            }
        });
}

pub fn resume(
    dir: &std::path::Path,
    previous: &std::ffi::OsStr,
) -> Result<crate::instance::Instance> {
    use std::io::Write;
    let path = dir.join("device-v2.json");
    ensure!(path.is_file(), "missing device settings");
    crate::config::Config::load(&path)?;
    let mut output = std::io::stdout().lock();
    writeln!(output, "OmniArrow {CURRENT}")?;
    output.flush()?;
    // Do not wake the process we are replacing. It still owns the instance
    // lock while the desktop receives our startup acknowledgement.
    for _ in 0..300 {
        if let Ok(Some(owner)) = crate::instance::Instance::acquire(dir, false) {
            #[cfg(windows)]
            if let Some(digest) = previous.to_str()
                && let Ok(exe) = std::env::current_exe().and_then(|p| p.canonicalize())
            {
                let _ = cache::remember_previous(dir, &exe, digest);
            }
            #[cfg(not(windows))]
            let _ = previous;
            return Ok(owner);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    anyhow::bail!("timed out waiting for previous version")
}
#[cfg(test)]
mod tests;

use anyhow::{Context, Result, ensure};
use aws_lc_rs::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    io::Read,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const ROOT: &str = "https://github.com/XKHoshizora/OmniArrow/releases";
const METADATA: &str = "OmniArrow-update.json";
const MAX_MANIFEST: u64 = 64 * 1024;
const MAX_PACKAGE: u64 = 128 * 1024 * 1024;
const PIN: &str = include_str!("update/public-key.hex");
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    payload: String,
    signature: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    schema: String,
    version: String,
    assets: Vec<Asset>,
}
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct Asset {
    name: String,
    size: u64,
    sha256: String,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
enum Target {
    Windows,
    Mac,
    Tar(&'static str),
    Deb(&'static str),
}
const TARGETS: [Target; 8] = [
    Target::Windows,
    Target::Mac,
    Target::Tar("x64"),
    Target::Tar("arm64"),
    Target::Tar("armv7hf"),
    Target::Deb("amd64"),
    Target::Deb("arm64"),
    Target::Deb("armhf"),
];
impl Target {
    fn name(self, v: &str) -> String {
        match self {
            Self::Windows => "omniarrow.exe".into(),
            Self::Mac => format!("OmniArrow-{v}-macos-universal-notarized.zip"),
            Self::Tar(arch) => format!("OmniArrow-{v}-linux-{arch}.tar.gz"),
            Self::Deb(arch) => format!("omniarrow_{v}_{arch}.deb"),
        }
    }
    fn current() -> Option<Self> {
        match (std::env::consts::OS, std::env::consts::ARCH) {
            ("windows", "x86_64") => Some(Self::Windows),
            ("macos", "aarch64" | "x86_64") => Some(Self::Mac),
            ("linux", arch) => {
                let (tar, deb) = match arch {
                    "x86_64" => ("x64", "amd64"),
                    "aarch64" => ("arm64", "arm64"),
                    "arm" if cfg!(target_abi = "eabihf") => ("armv7hf", "armhf"),
                    _ => return None,
                };
                let exe = std::env::current_exe().ok()?;
                if exe == std::path::Path::new("/usr/bin/omniarrow") {
                    return std::path::Path::new("/var/lib/dpkg/info/omniarrow.list")
                        .is_file()
                        .then_some(Self::Deb(deb));
                }
                Some(Self::Tar(tar))
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    asset: Asset,
    target: Target,
    #[cfg(target_os = "linux")]
    signed_manifest: Arc<[u8]>,
}
impl Release {
    pub fn size(&self) -> u64 {
        self.asset.size
    }
    pub fn package_manager(&self) -> bool {
        matches!(self.target, Target::Deb(_))
    }
    fn verify(&self, data: &[u8]) -> Result<()> {
        ensure!(
            data.len() as u64 == self.size()
                && hex::encode(Sha256::digest(data)) == self.asset.sha256,
            "package mismatch"
        );
        Ok(())
    }
    fn url(&self) -> String {
        format!("{ROOT}/download/v{}/{}", self.version, self.asset.name)
    }
}

// Authenticate the exact payload bytes before interpreting any filenames.
// The signed format is closed: no URLs, commands or filesystem paths.
fn verify_manifest(
    bytes: &[u8],
    pin: &str,
    installed: &str,
    target: Target,
) -> Result<Option<Release>> {
    ensure!(bytes.len() as u64 <= MAX_MANIFEST, "manifest too large");
    let envelope: Envelope = serde_json::from_slice(bytes)?;
    let key = hex::decode(pin.trim())?;
    let signature = hex::decode(envelope.signature)?;
    let payload = envelope.payload.as_bytes();
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, key)
        .verify(payload, &signature)
        .map_err(|_| anyhow::anyhow!("publisher verification failed"))?;
    let manifest: Manifest = serde_json::from_slice(payload)?;
    ensure!(
        manifest.schema == "org.omniarrow.desktop/update/1",
        "unexpected channel"
    );
    let version = Version::parse(&manifest.version)?;
    ensure!(
        version.pre.is_empty()
            && version.build.is_empty()
            && version.to_string() == manifest.version,
        "stable releases only"
    );
    ensure!(
        manifest.assets.len() == TARGETS.len(),
        "unexpected package set"
    );
    for t in TARGETS {
        let name = t.name(&manifest.version);
        let a = manifest
            .assets
            .iter()
            .find(|a| a.name == name)
            .context("missing package")?;
        ensure!(
            (1..=MAX_PACKAGE).contains(&a.size)
                && a.sha256.len() == 64
                && a.sha256
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
            "invalid package metadata"
        );
    }
    if version <= Version::parse(installed)? {
        return Ok(None);
    }
    let name = target.name(&manifest.version);
    let asset = manifest
        .assets
        .into_iter()
        .find(|a| a.name == name)
        .context("platform unsupported")?;
    Ok(Some(Release {
        version: manifest.version,
        asset,
        target,
        #[cfg(target_os = "linux")]
        signed_manifest: bytes.into(),
    }))
}

fn request(url: &str, seconds: u64) -> Result<impl Read + use<>> {
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .max_redirects(5)
        .user_agent("OmniArrow-Updater")
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_recv_body(Some(Duration::from_secs(20)))
        .timeout_global(Some(Duration::from_secs(seconds)))
        .build();
    let response = ureq::Agent::new_with_config(config).get(url).call()?;
    ensure!(response.status() == 200, "unexpected response");
    Ok(response.into_body().into_reader())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Problem {
    Network,
    Unverified,
    Install,
    Unsupported,
    Cancelled,
}
type Outcome<T> = std::result::Result<T, Problem>;

fn latest() -> Outcome<Option<Release>> {
    let target = Target::current().ok_or(Problem::Unsupported)?;
    let mut body = Vec::new();
    request(&format!("{ROOT}/latest/download/{METADATA}"), 30)
        .and_then(|r| Ok(r.take(MAX_MANIFEST + 1).read_to_end(&mut body)?))
        .map_err(|_| Problem::Network)?;
    verify_manifest(&body, PIN, CURRENT, target).map_err(|_| Problem::Unverified)
}

fn receive(mut reader: impl Read, release: &Release, progress: &Progress) -> Outcome<Vec<u8>> {
    let mut bytes = Vec::with_capacity(release.size() as usize);
    let mut chunk = [0u8; 32 * 1024];
    loop {
        if progress.cancel.load(Ordering::Acquire) {
            return Err(Problem::Cancelled);
        }
        let n = reader.read(&mut chunk).map_err(|_| Problem::Network)?;
        if n == 0 {
            break;
        }
        if (bytes.len() + n) as u64 > release.size() {
            return Err(Problem::Unverified);
        }
        bytes.extend_from_slice(&chunk[..n]);
        progress.bytes.store(bytes.len() as u64, Ordering::Relaxed);
    }
    release.verify(&bytes).map_err(|_| Problem::Unverified)?;
    Ok(bytes)
}

#[derive(Default)]
struct Progress {
    bytes: AtomicU64,
    cancel: AtomicBool,
}
#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Current,
    Available(Release),
    Downloading(Release),
    Ready(Release),
    Installing,
    Installer,
    Failed(Problem),
}
enum Reply {
    Checked(Option<Release>),
    Downloaded(Release, Vec<u8>),
    Restart,
    Installer,
}
#[derive(Default)]
pub struct Updater {
    pub state: State,
    job: Option<mpsc::Receiver<Outcome<Reply>>>,
    progress: Arc<Progress>,
    package: Option<Vec<u8>>,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
pub fn due(enabled: bool, last: u64, at: u64) -> bool {
    enabled && (last == 0 || last > at || at.saturating_sub(last) >= 86400)
}

impl Updater {
    fn start(&mut self, state: State, work: impl FnOnce() -> Outcome<Reply> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        self.state = state;
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
    }
    pub fn check(&mut self) {
        if self.job.is_none() && self.package.is_none() {
            self.start(State::Checking, || latest().map(Reply::Checked));
        }
    }
    pub fn download(&mut self) {
        let State::Available(release) = &self.state else {
            return;
        };
        let release = release.clone();
        self.progress = Arc::default();
        let progress = self.progress.clone();
        self.start(State::Downloading(release.clone()), move || {
            let reader = request(&release.url(), 300).map_err(|_| Problem::Network)?;
            let bytes = receive(reader, &release, &progress)?;
            Ok(Reply::Downloaded(release, bytes))
        });
    }
    pub fn cancel(&mut self) {
        if let State::Downloading(release) | State::Ready(release) = &self.state {
            self.progress.cancel.store(true, Ordering::Release);
            self.job = None;
            self.package = None;
            self.state = State::Available(release.clone());
        }
    }
    pub fn percent(&self) -> u64 {
        if let State::Downloading(r) = &self.state {
            self.progress.bytes.load(Ordering::Relaxed) * 100 / r.size()
        } else {
            0
        }
    }
    pub fn install(&mut self, dir: PathBuf) {
        let State::Ready(release) = &self.state else {
            return;
        };
        let Some(bytes) = self.package.take() else {
            return;
        };
        let release = release.clone();
        self.start(State::Installing, move || {
            release.verify(&bytes).map_err(|_| Problem::Unverified)?;
            if release.target != Target::current().ok_or(Problem::Unsupported)?
                || Version::parse(&release.version).ok() <= Version::parse(CURRENT).ok()
            {
                return Err(Problem::Unverified);
            }
            install::apply(&release, &bytes, &dir).map_err(|_| Problem::Install)?;
            Ok(if release.package_manager() {
                Reply::Installer
            } else {
                Reply::Restart
            })
        });
    }
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    /// True only once, after the verified replacement has started.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.job else { return false };
        let v = match rx.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => Err(Problem::Install),
        };
        self.job = None;
        self.state = match v {
            Ok(Reply::Checked(Some(r))) => State::Available(r),
            Ok(Reply::Checked(None)) => State::Current,
            Ok(Reply::Downloaded(r, bytes)) => {
                self.package = Some(bytes);
                State::Ready(r)
            }
            Ok(Reply::Installer) => State::Installer,
            Ok(Reply::Restart) => return true,
            Err(problem) => State::Failed(problem),
        };
        false
    }
}
impl Drop for Updater {
    fn drop(&mut self) {
        self.progress.cancel.store(true, Ordering::Release);
    }
}
