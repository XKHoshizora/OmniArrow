//! The .deb outlives xdg-open. Retain the signed manifest as proof of
//! ownership so a later installed copy can verify the package offline.
use super::*;

const PENDING: Duration = Duration::from_secs(14 * 86_400);

fn matches_package(path: &Path, release: &Release) -> Result<()> {
    let meta = regular(path, release.size())?;
    ensure!(meta.len() == release.size(), "package size changed");
    check_bytes(path, release)
}

fn check_bytes(path: &Path, release: &Release) -> Result<()> {
    let mut hash = Sha256::new();
    let count = std::io::copy(&mut File::open(path)?.take(release.size() + 1), &mut hash)?;
    ensure!(
        count == release.size() && hex::encode(hash.finalize()) == release.asset.sha256,
        "package changed"
    );
    Ok(())
}

fn partial(folder: &Path, release: &Release) -> PathBuf {
    folder.join(format!(".omniarrow-{}.part", release.asset.sha256))
}

// The receipt is locked by the caller. A crash between hard_link and
// unlink leaves exactly two names for the same verified package. Never
// remove an arbitrary additional link or a changed complete download.
fn clear_partial(part: &Path, dest: &Path, release: &Release) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let meta = plain(part)?;
    ensure!(
        meta.is_file() && meta.len() <= release.size(),
        "unexpected partial"
    );
    if meta.nlink() != 1 {
        let other = plain(dest)?;
        ensure!(
            meta.nlink() == 2
                && meta.dev() == other.dev()
                && meta.ino() == other.ino()
                && meta.len() == release.size(),
            "unrelated link"
        );
    }
    if meta.len() == release.size() {
        check_bytes(part, release)?;
    }
    fs::remove_file(part)?;
    Ok(())
}

pub(in crate::update) fn store(
    dir: &Path,
    release: &Release,
    data: &[u8],
) -> Result<(PathBuf, File)> {
    ensure!(release.package_manager(), "not a Debian package");
    release.verify(data)?;
    let folder = folder(dir, true)?;
    let dest = folder.join(&release.asset.name);
    let receipt = folder.join(format!("{}.receipt", release.asset.name));
    let part = partial(&folder, release);
    let lease = if receipt.try_exists()? {
        let (lease, bytes) = read_record(&receipt)?;
        ensure!(
            bytes.as_slice() == release.signed_manifest.as_ref(),
            "different package receipt"
        );
        // An explicit retry may replace an interrupted write immediately.
        if part.try_exists()? {
            clear_partial(&part, &dest, release)?;
        }
        lease
    } else {
        // Never adopt user files, even if they happen to have the same name.
        ensure!(
            !dest.try_exists()? && !part.try_exists()?,
            "occupied cache path"
        );
        create_record(&receipt, &release.signed_manifest)?
    };
    if !dest.try_exists()? {
        let mut file = File::create_new(&part)?;
        let result = (|| -> Result<()> {
            file.write_all(data)?;
            file.sync_all()?;
            drop(file);
            matches_package(&part, release)?;
            // A no-clobber publication within this directory.
            fs::hard_link(&part, &dest)?;
            Ok(())
        })();
        let _ = fs::remove_file(&part);
        result?;
    }
    matches_package(&dest, release)?;
    lease.set_modified(SystemTime::now())?;
    Ok((dest, lease))
}

pub(super) fn reclaim(receipt: &Path, target: Target, current: &str, pin: &str) -> Result<()> {
    ensure!(matches!(target, Target::Deb(_)), "system package only");
    let (lease, bytes) = read_record(receipt)?;
    let release = verify_manifest(&bytes, pin, "0.0.0", target)?.context("invalid receipt")?;
    let folder = receipt.parent().context("missing directory")?;
    ensure!(
        receipt == folder.join(format!("{}.receipt", release.asset.name)),
        "receipt mismatch"
    );
    let dest = folder.join(&release.asset.name);
    let part = partial(folder, &release);
    if part.try_exists()? {
        ensure!(expired(&lease, DAY), "recent download");
        clear_partial(&part, &dest, &release)?;
    }
    if dest.try_exists()? {
        let installed = Version::parse(&release.version)? <= Version::parse(current)?;
        ensure!(
            installed || expired(&lease, PENDING),
            "installer still pending"
        );
        matches_package(&dest, &release)?;
        fs::remove_file(dest)?;
    }
    drop(lease);
    fs::remove_file(receipt)?;
    Ok(())
}
