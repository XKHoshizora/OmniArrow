//! Activation runs only after a second, explicit action on the idle desktop.
//! No network value selects a command, an install directory or a backup path.
use super::*;
use std::{
    fs::{self, File},
    path::Path,
    process::{Command, Stdio},
};

#[cfg(any(windows, target_os = "macos", test))]
fn put(path: &Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;
    let mut file = File::create_new(path)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

#[cfg(target_os = "linux")]
fn unpack_tar(archive: &[u8], asset: &str, path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let expected =
        Path::new(asset.strip_suffix(".tar.gz").context("Linux archive")?).join("omniarrow");
    let decoder = flate2::read::GzDecoder::new(archive);
    let mut tar = tar::Archive::new(decoder.take(MAX_PACKAGE * 3));
    let mut found = false;
    for entry in tar.entries()? {
        let mut item = entry?;
        if item.path()?.as_ref() != expected {
            continue;
        }
        let size = item.size();
        ensure!(
            !found && item.header().entry_type().is_file() && (1..=MAX_PACKAGE).contains(&size),
            "invalid executable"
        );
        let mut dest = File::create_new(path)?;
        ensure!(
            std::io::copy(&mut item, &mut dest)? == size,
            "short executable"
        );
        dest.set_permissions(fs::Permissions::from_mode(0o755))?;
        dest.sync_all()?;
        found = true;
    }
    ensure!(found, "missing executable");
    Ok(())
}

#[cfg(target_os = "linux")]
fn system_installer(dir: &Path, release: &Release, data: &[u8]) -> Result<()> {
    // The desktop's package handler owns authentication and installation.
    // Leave the verified file in the private app directory until it is opened.
    use std::io::Write;
    let folder = dir.join("updates");
    fs::create_dir_all(&folder)?;
    ensure!(fs::symlink_metadata(&folder)?.is_dir(), "invalid cache");
    let dest = folder.join(&release.asset.name);
    let mut tmp = tempfile::NamedTempFile::new_in(&folder)?;
    tmp.write_all(data)?;
    tmp.as_file().sync_all()?;
    tmp.persist(&dest)?;
    let result = Command::new("/usr/bin/xdg-open")
        .arg(dest.canonicalize()?)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    ensure!(result.success(), "no package handler");
    Ok(())
}

#[cfg(target_os = "macos")]
fn mac_bundle(exe: &Path) -> Result<&Path> {
    let bundle = exe.ancestors().nth(3).context("not an application")?;
    ensure!(
        bundle.extension() == Some("app".as_ref())
            && exe == bundle.join("Contents/MacOS/omniarrow"),
        "not an app bundle"
    );
    Ok(bundle)
}
// codesign -R treats its operand as a file unless an inline expression
// starts with '='. Keep the whole expression in a single argument.
#[cfg(any(target_os = "macos", test))]
fn mac_requirement(team: &str) -> Result<String> {
    ensure!(
        team.len() == 10
            && team
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()),
        "no team"
    );
    Ok(format!(
        "=anchor apple generic and identifier \"org.omniarrow.desktop\" and certificate leaf[subject.OU] = \"{team}\""
    ))
}

#[cfg(target_os = "macos")]
fn unpack_mac(current: &Path, dir: &Path, archive: &[u8]) -> Result<PathBuf> {
    let zip = dir.join("payload.zip");
    put(&zip, archive)?;
    let expanded = dir.join("expanded");
    fs::create_dir(&expanded)?;
    ensure!(
        Command::new("/usr/bin/ditto")
            .args(["-x", "-k"])
            .arg(&zip)
            .arg(&expanded)
            .output()?
            .status
            .success(),
        "cannot unpack"
    );
    let candidate = expanded.join("Omni Arrow.app");
    ensure!(fs::symlink_metadata(&candidate)?.is_dir(), "missing bundle");
    let details = Command::new("/usr/bin/codesign")
        .args(["-dv", "--verbose=4"])
        .arg(current)
        .output()?;
    ensure!(details.status.success(), "missing developer identity");
    let output = String::from_utf8(details.stderr)?;
    let team = output
        .lines()
        .find_map(|l| l.strip_prefix("TeamIdentifier="))
        .context("unknown team")?;
    let requirement = mac_requirement(team)?;
    ensure!(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--deep", "--strict", "-R", &requirement])
            .arg(&candidate)
            .output()?
            .status
            .success(),
        "unexpected developer or bundle"
    );
    ensure!(
        Command::new("/usr/sbin/spctl")
            .args(["--assess", "--type", "execute"])
            .arg(&candidate)
            .output()?
            .status
            .success(),
        "Gatekeeper did not approve"
    );
    Ok(candidate)
}

// The previous image is retained until a process started from the real
// install location has loaded its config and reported its compiled version.
// In particular, a failed rollback must not let TempDir delete that image.
fn swap(
    current: &Path,
    new: &Path,
    backup: &Path,
    start: impl FnOnce() -> Result<()>,
) -> Result<()> {
    ensure!(!backup.try_exists()?, "existing backup");
    fs::rename(current, backup)?;
    if let Err(e) = fs::rename(new, current) {
        fs::rename(backup, current).context("restore previous image")?;
        return Err(e.into());
    }
    if let Err(e) = start() {
        fs::rename(current, new).context("set rejected image aside")?;
        fs::rename(backup, current).context("restore previous image")?;
        return Err(e);
    }
    Ok(())
}

fn launch(exe: &Path, dir: &Path, version: &str, previous: &str) -> Result<()> {
    let mut child = Command::new(exe)
        .arg("--after-update")
        .arg(previous)
        .arg("--config-dir")
        .arg(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut output = child.stdout.take().context("missing launch pipe")?;
    let (tx, rx) = mpsc::channel();
    let expected = format!("OmniArrow {version}\n").into_bytes();
    std::thread::spawn(move || {
        let mut ack = vec![0; expected.len()];
        let _ = tx.send(output.read_exact(&mut ack).is_ok() && ack == expected);
    });
    if rx.recv_timeout(Duration::from_secs(15)).unwrap_or(false) && child.try_wait()?.is_none() {
        return Ok(());
    }
    // Only the new process created above is ours to stop on failed startup.
    let _ = child.kill();
    let _ = child.wait();
    anyhow::bail!("new version did not start")
}

#[cfg(windows)]
fn previous_path(exe: &Path, digest: &str) -> Result<PathBuf> {
    ensure!(
        digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid digest"
    );
    Ok(exe.with_file_name(format!(".omniarrow-previous-{digest}.bin")))
}

#[cfg(windows)]
pub(super) fn clean_previous(digest: &str) -> Result<()> {
    let previous = previous_path(&std::env::current_exe()?, digest)?;
    let meta = fs::symlink_metadata(&previous)?;
    ensure!(
        meta.is_file() && meta.len() <= MAX_PACKAGE,
        "unexpected old image"
    );
    ensure!(
        hex::encode(Sha256::digest(fs::read(&previous)?)) == digest,
        "backup changed"
    );
    for _ in 0..50 {
        if fs::remove_file(&previous).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

pub(super) fn apply(release: &Release, bytes: &[u8], dir: &Path) -> Result<()> {
    let exe = std::env::current_exe()?.canonicalize()?;
    #[cfg(target_os = "linux")]
    if release.package_manager() {
        return system_installer(dir, release, bytes);
    }
    #[cfg(target_os = "macos")]
    let current = mac_bundle(&exe)?;
    #[cfg(not(target_os = "macos"))]
    let current = exe.as_path();
    let parent = current.parent().context("unknown install root")?;
    let stage = tempfile::Builder::new()
        .prefix(".omniarrow-stage-")
        .tempdir_in(parent)?;
    #[cfg(windows)]
    let (next, backup, previous) = {
        let next = stage.path().join("omniarrow.exe");
        put(&next, bytes)?;
        release.verify(&fs::read(&next)?)?;
        let sha = hex::encode(Sha256::digest(fs::read(current)?));
        (next, previous_path(current, &sha)?, sha)
    };
    #[cfg(target_os = "linux")]
    let (next, backup, previous) = {
        let next = stage.path().join("omniarrow");
        unpack_tar(bytes, &release.asset.name, &next)?;
        (next, stage.path().join("previous"), String::from("-"))
    };
    #[cfg(target_os = "macos")]
    let (next, backup, previous) = (
        unpack_mac(current, stage.path(), bytes)?,
        stage.path().join("previous.app"),
        String::from("-"),
    );
    let result = swap(current, &next, &backup, || {
        launch(&exe, dir, &release.version, &previous)
    });
    if result.is_err() && backup.exists() {
        let _ = stage.keep();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mac_requirement_is_an_inline_expression_for_the_same_team_and_app() {
        let expr = mac_requirement("ABCDEFGHI1").unwrap();
        assert_eq!(
            expr,
            r#"=anchor apple generic and identifier "org.omniarrow.desktop" and certificate leaf[subject.OU] = "ABCDEFGHI1""#
        );
        for invalid in ["", "not set", "ABCDEFGHI", "ABCDE\"1234", "abcde12345"] {
            assert!(mac_requirement(invalid).is_err());
        }
    }

    #[test]
    fn failed_launch_or_missing_candidate_restores_previous_image() {
        let dir = tempfile::tempdir().unwrap();
        let path = |p| dir.path().join(p);
        let old = path("stable");
        let new = path("new");
        let backup = path("saved");
        put(&old, b"stable").unwrap();
        assert!(swap(&old, &new, &backup, || Ok(())).is_err());
        assert_eq!(fs::read(&old).unwrap(), b"stable");
        put(&new, b"candidate").unwrap();
        assert!(swap(&old, &new, &backup, || anyhow::bail!("declined")).is_err());
        assert_eq!(fs::read(&old).unwrap(), b"stable");
        assert_eq!(fs::read(&new).unwrap(), b"candidate");
        assert!(!backup.exists());
        swap(&old, &new, &backup, || Ok(())).unwrap();
        assert_eq!(fs::read(&old).unwrap(), b"candidate");
        assert_eq!(fs::read(&backup).unwrap(), b"stable");
    }
    #[cfg(target_os = "linux")]
    #[test]
    fn only_extract_the_regular_binary_from_the_expected_folder() {
        use flate2::{Compression, write::GzEncoder};
        let mut tar = tar::Builder::new(GzEncoder::new(Vec::new(), Compression::fast()));
        for (name, data) in [("top/omniarrow", b"good"), ("root/omniarrow", b"nope")] {
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            header.set_mode(0o755);
            header.set_cksum();
            tar.append_data(&mut header, name, data.as_slice()).unwrap();
        }
        let archive = tar.into_inner().unwrap().finish().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("new");
        assert!(unpack_tar(&archive, "absent.tar.gz", &exe).is_err());
        assert!(!exe.exists());
        unpack_tar(&archive, "top.tar.gz", &exe).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"good");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}
