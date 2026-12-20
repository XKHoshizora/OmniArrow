//! The shell picker supplies a parent directory. Both setup and uninstall
//! own only a dedicated "Omni Arrow" child, never the selected parent itself.
use super::*;
use std::{
    io::Write,
    os::windows::{ffi::OsStrExt, fs::MetadataExt},
};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        System::Com::*,
        UI::Shell::*,
    },
    core::{HRESULT, PCWSTR},
};

const NAME: &str = "Omni Arrow";

pub(super) struct Location {
    initial: PathBuf,
    path: PathBuf,
    default: PathBuf,
    failed: bool,
    copied_until: f64,
}

impl Location {
    pub(super) fn new(initial: Option<String>) -> Result<Self> {
        // For packaged runs the bootstrapper passes its resolved shell path.
        let default = PathBuf::from(std::env::var_os("LOCALAPPDATA").context("LocalAppData")?)
            .join("Programs")
            .join(NAME);
        let initial = initial
            .map(PathBuf::from)
            .unwrap_or_else(|| default.clone());
        Ok(Self {
            path: initial.clone(),
            initial,
            default,
            failed: false,
            copied_until: 0.,
        })
    }

    pub(super) fn show(&mut self, ui: &mut Ui, r: Rect, editable: bool, owner: HWND, p: Palette) {
        let mut right = r.right();
        if editable {
            let change = rect(right - 82., r.top(), 82., r.height());
            if button(ui, change, tr!(setup_browse), None, Kind::Line, true, p).clicked() {
                match pick(&self.path, owner) {
                    Ok(Some(parent)) => {
                        self.path = destination(parent);
                        self.failed = !usable(&self.path);
                    }
                    Ok(None) => {}
                    Err(_) => self.failed = true,
                }
            }
            right = change.left() - 8.;
            if self.path != self.default {
                let reset = rect(right - 36., r.center().y - 18., 36., 36.);
                if button(ui, reset, "", Some(Glyph::Undo), Kind::Quiet, true, p)
                    .on_hover_text(tr!(setup_reset))
                    .clicked()
                {
                    self.path.clone_from(&self.default);
                    self.failed = false;
                }
                right = reset.left() - 4.;
            }
        }
        let field = Rect::from_min_max(r.min, pos2(right, r.bottom()));
        let path = self.path.to_string_lossy();
        let resp = target(
            ui,
            field,
            "setup-path",
            &tr!(copy_value, path),
            true,
            Sense::click(),
        );
        let hover = resp.hovered();
        let now = ui.input(|i| i.time);
        if resp.clicked() {
            ui.ctx().copy_text(path.to_string());
            self.copied_until = now + 1.5;
            ui.ctx().request_repaint_after(Duration::from_millis(1510));
        }
        let hint = if editable {
            path.to_string()
        } else {
            format!("{path}\n{}", tr!(setup_locked))
        };
        resp.on_hover_text(hint);
        let c = ui.painter();
        c.rect_filled(field, 9, if hover { p.wash } else { p.bg });
        outline(
            c,
            field,
            9,
            if self.failed {
                p.red
            } else if hover {
                p.blue
            } else {
                p.border
            },
        );
        let available = field.width() - 49.;
        let size = if measure(c, &path, 14., false) <= available {
            14.
        } else {
            12.
        };
        if measure(c, &path, size, false) <= available {
            text(
                c,
                field.left_center() + vec2(12., 0.),
                Align2::LEFT_CENTER,
                &path,
                size,
                false,
                p.ink,
            );
        } else {
            // Keep the final folder visible too. Hover and copy always use the original.
            let (first, last) = split_path(c, &path, available);
            for (line, dy) in [(first, -8.), (last, 8.)] {
                text(
                    c,
                    field.left_center() + vec2(12., dy),
                    Align2::LEFT_CENTER,
                    line,
                    12.,
                    false,
                    p.ink,
                );
            }
        }
        let copied = now < self.copied_until;
        icon(
            c,
            if copied { Glyph::Check } else { Glyph::Copy },
            field.right_center() - vec2(19., 0.),
            16.,
            if copied { p.green } else { p.muted },
        );
    }

    pub(super) fn error(&self) -> bool {
        self.failed
    }

    pub(super) fn confirm(&mut self) -> bool {
        self.failed =
            !usable(&self.path) || (self.path != self.initial && write_choice(&self.path).is_err());
        !self.failed
    }
}

fn split_path(c: &Painter, path: &str, width: f32) -> (String, String) {
    let mut start = String::new();
    for ch in path.chars() {
        if measure(c, &format!("{start}{ch}"), 12., false) > width {
            break;
        }
        start.push(ch);
    }
    // Prefer wrapping between directory names when both lines fit.
    if let Some(boundary) = start.rfind('\\')
        && boundary > 2
        && measure(c, &path[boundary + 1..], 12., false) <= width
    {
        return (
            path[..=boundary].to_owned(),
            path[boundary + 1..].to_owned(),
        );
    }
    let end = &path[start.len()..];
    if measure(c, end, 12., false) <= width {
        return (start, end.to_owned());
    }
    let mut tail = String::new();
    for ch in end.chars().rev() {
        if measure(c, &format!("…{ch}{tail}"), 12., false) > width {
            break;
        }
        tail.insert(0, ch);
    }
    (start, format!("…{tail}"))
}

fn destination(parent: PathBuf) -> PathBuf {
    if parent
        .file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case(NAME))
    {
        parent.with_file_name(NAME)
    } else {
        parent.join(NAME)
    }
}

fn usable(path: &Path) -> bool {
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
    let Some(value) = path.to_str() else {
        return false;
    };
    let bytes = value.as_bytes();
    if !path.is_absolute()
        || !bytes.first().is_some_and(u8::is_ascii_alphabetic)
        || bytes.get(1..3) != Some(b":\\")
        || path.file_name() != Some(NAME.as_ref())
        || value.encode_utf16().count() > 200
        || value.contains(['\n', '\r', '"'])
        || value.split('\\').any(|c| c.ends_with([' ', '.']))
    {
        return false;
    }
    let drive = [bytes[0] as u16, b':' as u16, b'\\' as u16, 0];
    // SAFETY: drive is exactly a NUL-terminated ASCII drive root.
    if !matches!(unsafe { GetDriveTypeW(drive.as_ptr()) }, 2 | 3) {
        return false;
    }
    for part in path.ancestors() {
        match part.symlink_metadata() {
            Ok(m) if m.is_dir() && m.file_attributes() & 0x400 == 0 => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => return false,
        }
    }
    match path.read_dir() {
        Ok(mut files) => files.next().is_none(),
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
    }
}

fn write_choice(path: &Path) -> Result<()> {
    let exe = std::env::current_exe()?;
    let output = exe
        .parent()
        .context("setup folder")?
        .join("destination.txt");
    // This is private NSIS scratch space. Use UTF-16LE even on non-CJK systems.
    let bytes: Vec<_> = path
        .as_os_str()
        .encode_wide()
        .flat_map(u16::to_le_bytes)
        .collect();
    std::fs::File::create_new(output)?.write_all(&bytes)?;
    Ok(())
}

fn pick(path: &Path, owner: HWND) -> windows::core::Result<Option<PathBuf>> {
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            // SAFETY: paired with one successful initialization on this thread.
            unsafe { CoUninitialize() };
        }
    }
    // SAFETY: this synchronous shell dialog runs on the owning UI thread.
    // COM interface references are dropped before the apartment guard.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _apartment = Apartment;
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(
            dialog.GetOptions()?
                | FOS_PICKFOLDERS
                | FOS_FORCEFILESYSTEM
                | FOS_PATHMUSTEXIST
                | FOS_DONTADDTORECENT
                | FOS_NOCHANGEDIR,
        )?;
        let title: Vec<u16> = tr!(setup_choose_folder).encode_utf16().chain([0]).collect();
        dialog.SetTitle(PCWSTR(title.as_ptr()))?;
        if let Some(parent) = path.ancestors().skip(1).find(|p| p.is_dir()) {
            let start: Vec<u16> = parent.as_os_str().encode_wide().chain([0]).collect();
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(start.as_ptr()), None)?;
            dialog.SetFolder(&item)?;
        }
        if let Err(err) = dialog.Show(Some(owner)) {
            return if err.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                Ok(None)
            } else {
                Err(err)
            };
        }
        let result = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let value = result.to_string();
        CoTaskMemFree(Some(result.0.cast()));
        Ok(Some(PathBuf::from(value?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dedicated_directory_and_long_paths() {
        let parent = PathBuf::from(r"E:\应用 安装");
        let app = parent.join(NAME);
        assert_eq!(destination(parent), app);
        assert_eq!(destination(app.clone()), app);
        assert!(!usable(Path::new(r"\\server\share\Omni Arrow")));
        assert!(!usable(Path::new(r"C:\Data\..\Omni Arrow")));
        assert!(!usable(Path::new(r"C:\Windows")));
        assert!(!usable(
            &PathBuf::from(r"C:\").join("あ".repeat(200)).join(NAME)
        ));
    }
}
