use crate::{
    layout::{self, Positions},
    link,
    router::{Device, Follow, SIDES, valid_name},
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

// Keep the v1 file intact for recovery. An unreadable v2 must never fall
// back to a classic-only trust record or generate a replacement identity.
#[derive(Deserialize)]
struct Previous {
    key: [u8; 32],
    name: String,
    peers: Vec<Device>,
    hosts: BTreeMap<String, String>,
    #[serde(default)]
    follow: Follow,
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Config {
    pub identity: link::Identity,
    pub signatures: BTreeMap<String, String>,
    pub name: String,
    pub peers: Vec<Device>,
    #[serde(default)]
    pub positions: Positions,
    pub hosts: BTreeMap<String, String>,
    #[serde(default)]
    pub follow: Follow,
}
impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let previous = path.with_file_name("device-v1.json");
        let create = !path.try_exists()?;
        let mut c: Self = if !create {
            serde_json::from_slice(&Zeroizing::new(fs::read(path)?))?
        } else if path.file_name() == Some("device-v2.json".as_ref()) && previous.try_exists()? {
            let old: Previous = serde_json::from_slice(&Zeroizing::new(fs::read(&previous)?))?;
            Self {
                identity: link::Identity::upgrade(old.key)?,
                signatures: BTreeMap::new(),
                positions: Positions::new(),
                name: old.name,
                peers: old.peers,
                hosts: old.hosts,
                follow: old.follow,
            }
        } else {
            let name = hostname::get()
                .ok()
                .and_then(|s| s.into_string().ok())
                .filter(|s| valid_name(s))
                .unwrap_or_else(|| "My computer".into());
            Self {
                identity: link::identity()?,
                signatures: BTreeMap::new(),
                positions: Positions::new(),
                name,
                peers: Vec::new(),
                hosts: BTreeMap::new(),
                follow: Follow::default(),
            }
        };
        ensure!(valid_name(&c.name), "invalid local name");
        let fingerprint = |f: &str| f.len() == 64 && f.bytes().all(|v| v.is_ascii_hexdigit());
        ensure!(
            c.hosts.values().all(|id| fingerprint(id))
                && c.signatures
                    .iter()
                    .all(|(id, pin)| fingerprint(id) && fingerprint(pin)),
            "invalid saved device identity"
        );
        for (i, p) in c.peers.iter().enumerate() {
            ensure!(
                p.valid()
                    && fingerprint(&p.id)
                    && SIDES.contains(&p.side.as_str())
                    && c.peers[..i]
                        .iter()
                        .all(|q| q.id != p.id && (!c.positions.is_empty() || q.side != p.side)),
                "invalid layout"
            );
        }
        if c.positions.is_empty() {
            c.positions = layout::aligned(&c.peers);
        }
        ensure!(
            layout::valid(&c.positions, &c.peers),
            "invalid screen coordinates"
        );
        if create {
            c.save(path)?;
        }
        Ok(c)
    }

    pub fn matches_signature(&self, id: &str, pin: &str) -> Result<bool> {
        let Some(saved) = self.signatures.get(id) else {
            return Ok(false);
        };
        ensure!(saved == pin, tr!(signature_changed));
        Ok(true)
    }
    pub fn prune_signatures(&mut self) {
        self.signatures.retain(|id, _| {
            self.peers.iter().any(|p| p.id == *id) || self.hosts.values().any(|p| p == id)
        });
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        let dir = path.parent().context("missing configuration directory")?;
        fs::create_dir_all(dir)?;
        let mut f = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(f.as_file_mut(), self)?;
        f.as_file().sync_all()?;
        f.persist(path)?;
        Ok(())
    }
}

pub fn default_dir() -> Result<PathBuf> {
    fn env(key: &str) -> Option<PathBuf> {
        std::env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    }
    #[cfg(windows)]
    let root = env("LOCALAPPDATA");
    #[cfg(target_os = "macos")]
    let root = env("HOME").map(|p| p.join("Library/Application Support"));
    #[cfg(target_os = "linux")]
    let root = env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|p| p.join(".config")));
    Ok(root
        .context("unable to locate config directory")?
        .join("OmniArrow"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_file_is_migrated_once_without_modification_or_silent_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("device-v1.json");
        let current = dir.path().join("device-v2.json");
        let v1 = serde_json::json!({"name":"机房 PC","key":vec![7u8;32],
            "peers":[],"hosts":{"192.168.1.2":"03".repeat(32)},"follow":"click"});
        let bytes = serde_json::to_vec(&v1).unwrap();
        fs::write(&original, &bytes).unwrap();
        let upgraded = Config::load(&current).unwrap();
        assert_eq!(upgraded.name, "机房 PC");
        assert!(matches!(upgraded.follow, Follow::Click));
        assert!(upgraded.signatures.is_empty());
        assert_eq!(upgraded.hosts.len(), 1);
        let persisted = fs::read(&current).unwrap();
        let v2: serde_json::Value = serde_json::from_slice(&persisted).unwrap();
        assert!(v2["identity"]["key"] == v1["key"]);
        assert!(v2["identity"]["signing_seed"] != v1["key"]);
        assert_eq!(fs::read(&original).unwrap(), bytes);
        let again = Config::load(&current).unwrap();
        assert!(serde_json::to_vec(&again).unwrap() == persisted);
        fs::write(&current, b"{}").unwrap();
        assert!(Config::load(&current).is_err());
        assert_eq!(fs::read(&current).unwrap(), b"{}");
    }
}
