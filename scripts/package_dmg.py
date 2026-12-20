"""Build a local preview DMG or distribute a previously notarized Omni Arrow ZIP."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import plistlib
import subprocess
import sys
import tempfile
import zipfile

import dmg_layout
from release_macos import (APP, BUNDLE_ID, EXE, PROFILE, default_archive, inspect_archive,
                           require, run, signing_identity, verify)

HDI = "/usr/bin/hdiutil"
DITTO = "/usr/bin/ditto"
SIGN = "/usr/bin/codesign"
XCRUN = "/usr/bin/xcrun"
POLICY = "/usr/sbin/spctl"
IMAGE_ID = BUNDLE_ID + ".dmg"


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify_app(app, version, identity):
    verify(app)
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    require(info.get("CFBundleIdentifier") == BUNDLE_ID
            and info.get("CFBundleShortVersionString") == version
            and info.get("CFBundleExecutable") == EXE, "App metadata mismatch")
    if identity:
        verify_signer(app, BUNDLE_ID, identity)
        run(XCRUN, "stapler", "validate", app)
        run(POLICY, "--assess", "--type", "execute", app)
    return digest(app / "Contents/MacOS" / EXE)


def verify_signer(path, identifier, identity):
    requirement = f'identifier "{identifier}" and anchor apple generic and certificate leaf = H"{identity}"'
    run(SIGN, "--verify", "--strict", "--all-architectures", "-R=" + requirement, path)


def volume_name(version, release):
    return f"Omni Arrow {version}" + ("" if release else " Preview")


def create_image(stage, work, version, release):
    label = volume_name(version, release)
    dmg_layout.artwork(stage, work, version)
    writable, image = work / "writable.dmg", work / "image.dmg"
    run(HDI, "create", "-volname", label, "-fs", "HFS+", "-format", "UDRW",
        "-srcfolder", stage, writable)
    # Resolve the alias on the actual file system. A second HFS+ volume
    # created from a folder would invalidate the background's file ID.
    mount = work / label
    mount.mkdir()
    run(HDI, "attach", "-readwrite", "-nobrowse", "-noautoopen", "-mountpoint", mount, writable)
    try:
        dmg_layout.arrange(mount, label)
    finally:
        run(HDI, "detach", mount)
    run(HDI, "convert", writable, "-format", "UDZO", "-o", image)
    return image


def verify_image(image, mount, version, identity, expected, expected_art=None):
    run(HDI, "verify", image)
    mount.mkdir()
    run(HDI, "attach", "-readonly", "-nobrowse", "-noautoopen", "-mountpoint", mount, image)
    try:
        link = mount / "Applications"
        require(link.is_symlink() and os.readlink(link) == "/Applications", "Invalid Applications link")
        app = mount / APP
        require(app.is_dir() and not app.is_symlink(), "App is missing or a link")
        require(verify_app(app, version, identity) == expected, "Mounted application changed")
        dmg_layout.verify(mount, volume_name(version, bool(identity)), expected_art)
    finally:
        run(HDI, "detach", mount)


def notarize(image, identity, profile, resume):
    verify_signer(image, IMAGE_ID, identity)
    args = ("info", resume) if resume else ("submit", image, "--wait")
    data = json.loads(run(XCRUN, "notarytool", *args, "--keychain-profile", profile,
                          "--output-format", "json"))
    print("DMG submission", data.get("id"), data.get("status"), flush=True)
    require(data.get("id") and data.get("status") == "Accepted"
            and (not resume or resume == data["id"]), "DMG notarization has not been accepted")
    run(XCRUN, "stapler", "staple", image)
    run(XCRUN, "stapler", "validate", image)
    verify_signer(image, IMAGE_ID, identity)
    run(POLICY, "--assess", "--type", "open", "--context", "context:primary-signature", image)


def build(archive, action, selected=None, profile=PROFILE, resume=None):
    require(sys.platform == "darwin", "Run on macOS")
    require(action in ("preview", "notarize"), "Unsupported action")
    release = action == "notarize"
    require(not resume or release, "Only notarize supports --resume-id")
    version, raw = inspect_archive(archive)
    base = archive.with_suffix("")
    output = base.with_name(base.name + ("-notarized.dmg" if release else "-preview.dmg"))
    require(not output.exists(), f"Output already exists: {output.name}")
    pending = base.with_name(base.name + "-pending.dmg")
    if release:
        require(not pending.is_symlink() and (pending.is_file() if resume else not pending.exists()),
                "Check the pending DMG and use --resume-id for existing submissions")
        source = base.with_name(base.name + "-notarized.zip")
        require(source.is_file() and not source.is_symlink(), "First run release_macos.py notarize")
        identity = signing_identity(selected)
    else:
        identity = None
    with tempfile.TemporaryDirectory(dir=archive.parent) as tmp:
        work = Path(tmp)
        if not release:
            source = work / "preview.zip"
            source.write_bytes(raw)
        stage = work / "stage"
        stage.mkdir()
        run(DITTO, "-x", "-k", source, stage)
        require(list(stage.iterdir()) == [stage / APP] and not (stage / APP).is_symlink(),
                "Unexpected ZIP contents")
        expected = verify_app(stage / APP, version, identity)
        (stage / "Applications").symlink_to("/Applications", target_is_directory=True)
        expected_art = None
        if not resume:
            image = create_image(stage, work, version, release)
            expected_art = (stage / dmg_layout.BACKGROUND).read_bytes()
            if release:
                run(SIGN, "--sign", identity, "--timestamp", "--identifier", IMAGE_ID, image)
                verify_image(image, work / "before", version, identity, expected, expected_art)
                os.link(image, pending)
                image.unlink()
        if release:
            print("Checking existing DMG submission" if resume else "Submitting signed DMG to Apple",
                  flush=True)
            notarize(pending, identity, profile, resume)
            image = pending
        verify_image(image, work / "after", version, identity, expected, expected_art)
        os.link(image, output)
        if release:
            pending.unlink()
    print(output.name, "SHA-256", digest(output))
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["preview", "notarize"])
    parser.add_argument("--archive", type=Path, help="Trusted original preview ZIP")
    parser.add_argument("--identity", help="Developer ID Application fingerprint")
    parser.add_argument("--profile", default=PROFILE)
    parser.add_argument("--resume-id", help="Check a pending submission without another upload")
    args = parser.parse_args()
    try:
        build((args.archive or default_archive()).resolve(strict=True), args.action,
              args.identity, args.profile, args.resume_id)
    except subprocess.CalledProcessError as exc:
        raise SystemExit(f"{Path(exc.cmd[0]).name} failed ({exc.returncode}). Check notarytool history before retrying any submission.") from None
    except (OSError, ValueError, zipfile.BadZipFile, plistlib.InvalidFileException) as exc:
        raise SystemExit(str(exc)) from None


if __name__ == "__main__":
    main()
