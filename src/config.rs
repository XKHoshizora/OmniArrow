use crate::{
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

#[derive(Clone, Deserialize, Serialize)]
pub struct Config {
    pub key: [u8; 32],
    pub name: String,
    pub peers: Vec<Device>,
    pub hosts: BTreeMap<String, String>,
    #[serde(default)]
    pub follow: Follow,
}
impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.try_exists()? {
            let name = hostname::get()
                .ok()
                .and_then(|s| s.into_string().ok())
                .filter(|s| valid_name(s))
                .unwrap_or_else(|| "My computer".into());
            let c = Self {
                key: link::identity()?,
                name,
                peers: Vec::new(),
                hosts: BTreeMap::new(),
                follow: Follow::default(),
            };
            c.save(path)?;
            return Ok(c);
        }
        let c: Self = serde_json::from_slice(&fs::read(path)?)?;
        ensure!(valid_name(&c.name), "invalid local name");
        for (i, p) in c.peers.iter().enumerate() {
            ensure!(
                p.valid()
                    && p.id.len() == 64
                    && SIDES.contains(&p.side.as_str())
                    && c.peers[..i]
                        .iter()
                        .all(|q| q.id != p.id && q.side != p.side),
                "invalid layout"
            );
        }
        Ok(c)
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
