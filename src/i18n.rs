//! One application process owns one profile. Switching languages affects
//! future UI text, errors and the native tray without restarting a session.
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{
        OnceLock,
        atomic::{AtomicU8, Ordering},
    },
};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
#[repr(u8)]
pub enum Language {
    #[default]
    System,
    Zh,
    En,
    Ja,
}

impl Language {
    pub fn label(self) -> &'static str {
        match self {
            Self::System => messages::system(),
            Self::Zh => "简体中文",
            Self::En => "English",
            Self::Ja => "日本語",
        }
    }
    fn detect(tag: &str) -> Self {
        match tag
            .split(['-', '_', '.'])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str()
        {
            "zh" => Self::Zh,
            "ja" => Self::Ja,
            _ => Self::En,
        }
    }
}

const FILE: &str = "language-v1.json";
static LANGUAGE: AtomicU8 = AtomicU8::new(Language::System as u8);

#[cfg(windows)]
pub fn setup_language(choice: Language) {
    LANGUAGE.store(choice as u8, Ordering::Relaxed);
}

pub fn initialize(dir: &Path) {
    let choice: Language = std::fs::read(dir.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    #[cfg(feature = "ui-preview")]
    let choice = if std::env::var_os("OA_PREVIEW_TO").is_some() {
        std::env::var("OA_PREVIEW_LANG")
            .map(|lang| Language::detect(&lang))
            .unwrap_or(choice)
    } else {
        choice
    };
    LANGUAGE.store(choice as u8, Ordering::Relaxed);
}

pub fn save(dir: &Path, choice: Language) -> anyhow::Result<()> {
    let mut f = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(f.as_file_mut(), &choice)?;
    f.as_file().sync_all()?;
    f.persist(dir.join(FILE))?;
    LANGUAGE.store(choice as u8, Ordering::Relaxed);
    Ok(())
}

pub fn preference() -> Language {
    match LANGUAGE.load(Ordering::Relaxed) {
        1 => Language::Zh,
        2 => Language::En,
        3 => Language::Ja,
        _ => Language::System,
    }
}

#[cfg(test)]
thread_local! {
    // Render several languages in parallel with tests that expect their
    // default locale. The application still owns one locale at runtime.
    pub(crate) static RENDER_LOCALE:std::cell::Cell<Option<Language>>=const {std::cell::Cell::new(None)};
}
pub fn current() -> Language {
    #[cfg(test)]
    if let Some(lang) = RENDER_LOCALE.get() {
        return lang;
    }
    static DETECTED: OnceLock<Language> = OnceLock::new();
    match preference() {
        Language::System if cfg!(test) => Language::Zh,
        Language::System => *DETECTED
            .get_or_init(|| Language::detect(&sys_locale::get_locale().unwrap_or_default())),
        lang => lang,
    }
}
fn index() -> usize {
    current() as usize - 1
}

// Some strings are specific to one OS or to the browser console.
#[allow(dead_code)]
pub(crate) mod messages {
    include!(concat!(env!("OUT_DIR"), "/messages.rs"));
}

macro_rules! tr {
    ($id:ident $(, $arg:expr)* $(,)?) => { $crate::i18n::messages::$id($(&$arg),*) };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalize_locales() {
        for (tag, want) in [
            ("ja_JP.UTF-8", Language::Ja),
            ("ZH-hans-CN", Language::Zh),
            ("en-US", Language::En),
            ("fr", Language::En),
            ("C", Language::En),
        ] {
            assert_eq!(Language::detect(tag), want);
        }
    }
}
