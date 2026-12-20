//! Integration for the installed copy only. The ZIP must not change a different
//! copy's startup settings or its Windows "Installed apps" version.
use std::{path::PathBuf, ptr};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::*,
};

const APP: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\OmniArrow";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "Omni Arrow";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn read(key: &str, name: &str) -> Result<Option<String>, ()> {
    let mut buf = vec![0u16; 4096];
    let mut bytes = (buf.len() * 2) as u32;
    // SAFETY: string arguments stay alive for the call and the buffer's byte
    // capacity is supplied. Reject errors, other registry types and oversize values.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    match result {
        ERROR_FILE_NOT_FOUND => Ok(None),
        ERROR_SUCCESS if bytes >= 2 && bytes.is_multiple_of(2) => {
            String::from_utf16(&buf[..bytes as usize / 2 - 1])
                .map(Some)
                .map_err(|_| ())
        }
        _ => Err(()),
    }
}

fn write(key: &str, name: &str, text: &str) -> bool {
    let data = wide(text);
    // SAFETY: NUL-terminated names and data are valid for the whole call.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            REG_SZ,
            data.as_ptr().cast(),
            (data.len() * 2) as u32,
        ) == ERROR_SUCCESS
    }
}

fn installed() -> Option<String> {
    let root = PathBuf::from(read(APP, "InstallLocation").ok()??);
    if !root.is_absolute() || root.file_name()? != NAME {
        return None;
    }
    let exe = root.join("omniarrow.exe");
    let current = std::env::current_exe().ok()?.canonicalize().ok()?;
    (exe.canonicalize().ok()? == current).then(|| format!("\"{}\" --on-login", exe.display()))
}

pub fn sync_version() {
    let current = env!("CARGO_PKG_VERSION");
    if installed().is_some()
        && read(APP, "DisplayVersion").ok().flatten().as_deref() != Some(current)
    {
        write(APP, "DisplayVersion", current);
    }
}

// A missing entry is off. A foreign command is never overwritten or deleted.
fn status(expected: &str) -> Option<bool> {
    match read(RUN, NAME).ok()? {
        None => Some(false),
        Some(value) if value == expected => Some(true),
        _ => None,
    }
}

pub fn login_enabled() -> Option<bool> {
    status(&installed()?)
}

pub fn set_login(enabled: bool) -> bool {
    let Some(command) = installed() else {
        return false;
    };
    let Some(previous) = status(&command) else {
        return false;
    };
    if enabled == previous {
        return true;
    }
    if enabled {
        write(RUN, NAME, &command)
    } else {
        // SAFETY: the checked current-user value is the only value removed.
        unsafe {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide(NAME).as_ptr())
                == ERROR_SUCCESS
        }
    }
}
