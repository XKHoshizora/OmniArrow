//! Read only the active project's poster. Never run a workshop executable,
//! read a video frame, search through a library, or fall back to a screenshot.
use super::*;
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
    },
};
static COVER: AtomicBool = AtomicBool::new(false);
pub(crate) fn using_cover() -> bool {
    COVER.load(Ordering::Relaxed)
}
pub(super) fn no_cover() {
    COVER.store(false, Ordering::Relaxed);
}
pub(super) fn active_folder() -> Option<PathBuf> {
    // Only query the path of the running wallpaper provider. No shell invocation.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = Process32FirstW(snapshot, &mut entry);
        let mut folder = None;
        while found != 0 {
            let n = entry.szExeFile.iter().position(|x| *x == 0).unwrap_or(0);
            let name = String::from_utf16_lossy(&entry.szExeFile[..n]).to_ascii_lowercase();
            if matches!(name.as_str(), "wallpaper32.exe" | "wallpaper64.exe") {
                let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, entry.th32ProcessID);
                if !handle.is_null() {
                    let mut buf = vec![0u16; 32768];
                    let mut len = buf.len() as u32;
                    let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
                    CloseHandle(handle);
                    if ok != 0 {
                        let path = PathBuf::from(OsString::from_wide(&buf[..len as usize]));
                        if local(&path)
                            && path
                                .file_name()
                                .and_then(|s| s.to_str())
                                .is_some_and(|s| s.eq_ignore_ascii_case(&name))
                        {
                            folder = path.parent().map(Path::to_owned);
                            break;
                        }
                    }
                }
            }
            found = Process32NextW(snapshot, &mut entry)
        }
        CloseHandle(snapshot);
        folder
    }
}

fn local(p: &Path) -> bool {
    p.is_absolute()
        && matches!(p.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
        && !p
            .components()
            .any(|v| matches!(v, std::path::Component::ParentDir))
}
fn json(file: &Path) -> Option<serde_json::Value> {
    if !local(file) || file.symlink_metadata().ok()?.file_type().is_symlink() {
        return None;
    }
    let data = std::fs::File::open(file).ok()?;
    let meta = data.metadata().ok()?;
    if !meta.is_file() || meta.len() > 4 * 1024 * 1024 {
        return None;
    }
    let mut bytes = Vec::new();
    use std::io::Read;
    data.take(4 * 1024 * 1024).read_to_end(&mut bytes).ok()?;
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).ok()
}
fn poster(root: &Path, user: &str) -> Option<PathBuf> {
    let cfg = json(&root.join("config.json"))?;
    let profile = cfg
        .as_object()?
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(user))?
        .1;
    let active = profile
        .pointer("/general/wallpaperconfig/selectedwallpapers/Monitor0/file")?
        .as_str()?;
    let file = Path::new(active);
    if !local(file) {
        return None;
    }
    let folder = file.parent()?;
    let workshop = folder
        .parent()
        .is_some_and(|p| p.ends_with("workshop/content/431960"))
        && folder
            .file_name()?
            .to_str()?
            .bytes()
            .all(|b| b.is_ascii_digit());
    if !workshop && !folder.starts_with(root.join("projects")) {
        return None;
    }
    let project = json(&folder.join("project.json"))?;
    let name = project.get("preview")?.as_str()?;
    if name.contains(['/', '\\', ':'])
        || !matches!(
            Path::new(name)
                .extension()?
                .to_str()?
                .to_ascii_lowercase()
                .as_str(),
            "jpg" | "jpeg" | "png" | "bmp" | "tif" | "tiff"
        )
    {
        return None;
    }
    let path = folder.join(name);
    if !path.symlink_metadata().ok()?.file_type().is_file() {
        return None;
    }
    Some(path)
}
pub(super) fn cover(folder: &Path) -> Option<Frame> {
    no_cover();
    let file = poster(folder, &std::env::var("USERNAME").ok()?)?;
    let frame = wallpaper(&file)?;
    COVER.store(true, Ordering::Relaxed);
    Some(frame)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_selected_cover_only() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("workshop/content/431960/123");
        std::fs::create_dir_all(&folder).unwrap();
        let cfg = serde_json::json!({"Tester":{"general":{"wallpaperconfig":{"selectedwallpapers":{"Monitor0":{"file":folder.join("scene.pkg")}}}}}});
        std::fs::write(dir.path().join("config.json"), cfg.to_string()).unwrap();
        std::fs::write(folder.join("preview.jpg"), b"test").unwrap();
        for (name, ok) in [
            ("preview.jpg", true),
            ("../private.jpg", false),
            ("file.jpg:alt", false),
            ("scene.pkg", false),
        ] {
            std::fs::write(
                folder.join("project.json"),
                serde_json::json!({"preview":name}).to_string(),
            )
            .unwrap();
            assert_eq!(poster(dir.path(), "tester").is_some(), ok);
            assert!(poster(dir.path(), "other").is_none());
        }
    }
}
