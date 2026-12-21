use super::*;

fn age(path: &Path, days: u32) {
    File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(SystemTime::now() - DAY * days)
        .unwrap();
}

#[test]
fn clean_exit_and_crash_recovery_are_scoped_to_one_installation() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let install = tempfile::tempdir()?;
    let parent = install.path();
    let exe = parent.join("current");
    let create = || Stage::new(profile.path(), &exe, parent);
    let stage = create()?;
    let path = stage.path().to_owned();
    let record = stage.record.clone();
    drop(stage);
    assert!(!record.exists() && !path.exists());

    let mut stage = create()?;
    let path = stage.path().to_owned();
    let record = stage.record.clone();
    let name = path.file_name().unwrap().to_str().unwrap();
    assert!(stage_name(name));
    assert!(!stage_name(".omniarrow-stage-../other"));
    let payload = path.join(if cfg!(windows) {
        "omniarrow.exe"
    } else if cfg!(target_os = "macos") {
        "payload.zip"
    } else {
        "omniarrow"
    });
    fs::write(&payload, "payload")?;
    stage.cleanup = Cleanup::Preserve;
    assert!(read_record(&record).is_err());
    drop(stage);
    let reclaim = || reclaim_stage(parent, &exe, &record, name);
    assert!(reclaim().is_err());
    age(&record, 2);
    assert!(reclaim_stage(parent, &parent.join("other"), &record, name).is_err());
    let (lease, _) = read_record(&record)?;
    assert!(reclaim().is_err());
    drop(lease);
    for file in ["previous", "previous.app", "user-data"] {
        let extra = path.join(file);
        fs::write(&extra, "retain")?;
        assert!(reclaim().is_err());
        assert!(payload.exists() && record.exists() && extra.exists());
        fs::remove_file(extra)?;
    }
    let tag = path.join(OWNER);
    fs::write(&tag, "unrelated")?;
    assert!(reclaim().is_err());
    assert!(payload.exists());
    fs::write(tag, binding(&exe, name))?;
    reclaim()?;
    assert!(!record.exists() && !path.exists());
    Ok(())
}

#[test]
fn backup_retirement_requires_a_valid_receipt_and_unchanged_images() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let exe = dir.join("omniarrow.exe");
    let digest = hex::encode(Sha256::digest(b"older"));
    let previous = install::previous_path(&exe, &digest)?;
    let name = format!("{PREVIOUS}{digest}");
    let record = folder(dir, true)?.join(&name);
    fs::write(&exe, "newer")?;
    fs::write(&previous, "older")?;
    let retire = || retire_previous(&exe, &record, &name);
    assert!(retire().is_err());
    remember_previous(dir, &exe, &digest)?;
    assert!(retire_previous(&dir.join("other.exe"), &record, &name).is_err());
    fs::write(&exe, "unrelated")?;
    assert!(retire().is_err());
    fs::write(&exe, "newer")?;
    fs::write(&previous, "changed")?;
    assert!(retire().is_err());
    fs::write(&previous, "older")?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let _busy = File::options().read(true).share_mode(1).open(&previous)?;
        assert!(retire().is_err());
    }
    assert!(record.exists() && previous.exists());
    retire()?;
    assert!(!previous.exists() && !record.exists());
    assert_eq!(fs::read(exe)?, b"newer");
    Ok(())
}

#[test]
fn mac_staging_accepts_only_known_bundle_contents() {
    assert!(mac_entry("expanded/Omni Arrow.app/Contents/MacOS", true));
    assert!(mac_entry(
        "expanded/Omni Arrow.app/Contents/Resources/ja.lproj/Getting Started.md",
        false
    ));
    assert!(!mac_entry(
        "expanded/Omni Arrow.app/Contents/MacOS/other",
        false
    ));
    assert!(!mac_entry(
        "expanded/Omni Arrow.app/Contents/Resources",
        false
    ));
    assert!(!mac_entry("previous.app", true));
}

#[cfg(unix)]
#[test]
fn no_linked_profiles_files_or_cache_roots() -> Result<()> {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir()?;
    let other = tempfile::tempdir()?;
    let dir = tmp.path();
    let file = other.path().join("outside");
    fs::write(&file, b"user")?;
    symlink(other.path(), dir.join("updates"))?;
    assert!(folder(dir, true).is_err());
    assert!(folder(&dir.join("updates"), true).is_err());
    symlink(&file, dir.join("linked"))?;
    assert!(regular(&dir.join("linked"), MAX_PACKAGE).is_err());
    fs::hard_link(&file, dir.join("alias"))?;
    assert!(regular(&dir.join("alias"), MAX_PACKAGE).is_err());
    assert_eq!(fs::read(file)?, b"user");
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn debian_keeps_pending_installers_then_expires_only_signed_matching_packages() -> Result<()> {
    use crate::update::tests::{fixture, sign};
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let target = Target::Deb("arm64");
    let (bytes, pin) = sign(fixture("2.0.0"));
    let release = verify_manifest(&bytes, &pin, "1.0.0", target)?.unwrap();
    let save = || debian::store(dir, &release, b"test");
    let cache = folder(dir, true)?;
    let path = cache.join(&release.asset.name);
    let proof = cache.join(format!("{}.receipt", release.asset.name));
    let clear = |version| debian::reclaim(&proof, target, version, &pin);
    fs::write(&path, b"test")?;
    assert!(save().is_err());
    assert!(!proof.exists());
    fs::remove_file(&path)?;
    let (package, lease) = save()?;
    assert_eq!(package, path);
    assert!(clear("2.0.0").is_err());
    drop(lease);
    assert!(clear("1.0.0").is_err());
    assert!(debian::reclaim(&proof, Target::Deb("amd64"), "2.0.0", &pin).is_err());
    assert!(debian::reclaim(&proof, target, "2.0.0", PIN).is_err());
    fs::write(&path, b"user")?;
    assert!(clear("2.0.0").is_err());
    assert_eq!(fs::read(&path)?, b"user");
    fs::write(&path, b"test")?;
    clear("2.0.0")?;
    assert!(!path.exists() && !proof.exists());

    drop(save()?);
    age(&proof, 15);
    clear("1.0.0")?;
    assert!(!path.exists() && !proof.exists());
    drop(save()?);
    fs::remove_file(&path)?;
    let part = cache.join(format!(".omniarrow-{}.part", release.asset.sha256));
    fs::write(&part, b"te")?;
    assert!(clear("1.0.0").is_err());
    drop(save()?);
    assert!(path.exists() && !part.exists());
    fs::hard_link(&path, &part)?;
    drop(save()?);
    assert!(path.exists() && !part.exists());
    fs::hard_link(&path, &part)?;
    age(&proof, 2);
    clear("2.0.0")?;
    assert!(!part.exists() && !path.exists());
    drop(save()?);
    fs::remove_file(&path)?;
    fs::write(&part, b"te")?;
    age(&proof, 2);
    clear("1.0.0")?;
    assert!(!part.exists() && !proof.exists());
    Ok(())
}

#[test]
fn current_run_also_preserves_unrecognised_files_and_rollback_material() -> Result<()> {
    let profile = tempfile::tempdir()?;
    let install = tempfile::tempdir()?;
    let parent = install.path();
    let exe = parent.join("current");
    for cleanup in [Cleanup::Payload, Cleanup::Installed] {
        let mut stage = Stage::new(profile.path(), &exe, parent)?;
        let path = stage.path().to_owned();
        let record = stage.record.clone();
        let extra = path.join("keep-me");
        fs::write(&extra, "keep")?;
        stage.cleanup = cleanup;
        drop(stage);
        assert_eq!(fs::read(extra)?, b"keep");
        assert!(path.join(OWNER).exists() && record.exists());
    }
    #[cfg(target_os = "linux")]
    for cleanup in [Cleanup::Payload, Cleanup::Installed] {
        let mut stage = Stage::new(profile.path(), &exe, parent)?;
        let path = stage.path().to_owned();
        let old = path.join("previous");
        fs::write(&old, "old")?;
        stage.cleanup = cleanup;
        drop(stage);
        assert_eq!(old.exists(), cleanup == Cleanup::Payload);
    }
    #[cfg(target_os = "macos")]
    for cleanup in [Cleanup::Payload, Cleanup::Installed] {
        let mut stage = Stage::new(profile.path(), &exe, parent)?;
        let old = stage.path().join("previous.app/Contents/MacOS/omniarrow");
        fs::create_dir_all(old.parent().unwrap())?;
        fs::write(&old, "old")?;
        stage.cleanup = cleanup;
        drop(stage);
        assert_eq!(old.exists(), cleanup == Cleanup::Payload);
    }
    Ok(())
}

#[cfg(windows)]
#[test]
fn a_locked_stage_keeps_both_receipts_until_safe_retry() -> Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    let profile = tempfile::tempdir()?;
    let install = tempfile::tempdir()?;
    let parent = install.path();
    let exe = parent.join("current");
    let stage = Stage::new(profile.path(), &exe, parent)?;
    let path = stage.path().to_owned();
    let record = stage.record.clone();
    let payload = path.join("omniarrow.exe");
    fs::write(&payload, "partial")?;
    let busy = File::options().read(true).share_mode(1).open(&payload)?;
    drop(stage);
    assert!(path.join(OWNER).exists() && record.exists() && payload.exists());
    drop(busy);
    age(&record, 2);
    sweep(profile.path(), &exe)?;
    assert!(!path.exists() && !record.exists());
    Ok(())
}
