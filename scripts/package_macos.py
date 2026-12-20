"""Assemble and ad-hoc sign the Universal 2 menu bar app. No distribution keys."""
import argparse
import hashlib
import os
from pathlib import Path
import plistlib
import shutil
import struct
import subprocess
import sys
import tempfile
import tomllib
import zipfile

from package import ROOT, check_binary


def run(*args):
    subprocess.run(args, check=True, cwd=ROOT)


def verify_adhoc(contents, fat):
    """Check our two ad-hoc SHA-256 code directories and bundle resource seal.

    rcodesign verify expects a CMS certificate even for ad-hoc signatures.
    On Apple runners the full codesign --verify check below is authoritative.
    """
    manifest = (contents / "_CodeSignature/CodeResources").read_bytes()
    resources = plistlib.loads(manifest)["files2"]
    for path in (contents / "Resources").rglob("*"):
        if path.is_dir():
            continue
        name = path.relative_to(contents).as_posix()
        if hashlib.sha256(path.read_bytes()).digest() != resources[name]["hash2"]:
            raise SystemExit(f"Invalid sealed resource: {name}")
    for arch in (8, 28):
        cpu, _, offset, size, _ = struct.unpack_from(">5I", fat, arch)
        image = fat[offset:offset + size]
        if struct.unpack_from("<II", image) != (0xfeedfacf, cpu):
            raise SystemExit("Unexpected Mach-O slice")
        pos = 32
        for _ in range(struct.unpack_from("<I", image, 16)[0]):
            cmd, length = struct.unpack_from("<II", image, pos)
            if cmd == 0x1D:  # LC_CODE_SIGNATURE
                start, length = struct.unpack_from("<II", image, pos + 8)
                signature = image[start:start + length]
                break
            pos += length
        else:
            raise SystemExit("Missing Mach-O signature")
        magic, _, count = struct.unpack_from(">III", signature)
        index = dict(struct.iter_unpack(">II", signature[12:12 + 8 * count]))
        directory = signature[index[0]:]
        header, _, _, flags, hashes, _, special, pages, limit = struct.unpack_from(">9I", directory)
        page = 1 << directory[39]
        if (magic != 0xfade0cc0 or header != 0xfade0c02 or not flags & 2
                or directory[36:38] != bytes([32, 2]) or special < 3
                or limit != start or pages != (limit + page - 1) // page):
            raise SystemExit("Invalid ad-hoc code directory")
        for slot in [-3, -1, *range(pages)]:
            if slot == -3:
                data = manifest
            elif slot == -1:
                data = (contents / "Info.plist").read_bytes()
            else:
                data = image[slot * page:min(limit, (slot + 1) * page)]
            i = hashes + 32 * slot
            if hashlib.sha256(data).digest() != directory[i:i + 32]:
                raise SystemExit(f"Invalid SHA-256 in Mach-O slot {slot}")
        print(f"Verified {pages} pages and sealed resources for CPU {cpu:#x}")


def build(arm, intel, signer):
    for arch, path in [("aarch64", arm), ("x86_64", intel)]:
        check_binary(arch + "-apple-darwin", path.read_bytes())
    version = tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))["package"]["version"]
    output = ROOT / "dist" / f"OmniArrow-{version}-macos-universal.zip"
    output.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        app = Path(tmp) / "Omni Arrow.app"
        contents = app / "Contents"
        executable = contents / "MacOS" / "omniarrow"
        res = contents / "Resources"
        executable.parent.mkdir(parents=True)
        res.mkdir()
        info = {
            "CFBundleDevelopmentRegion": "en",
            "CFBundleLocalizations": ["en", "zh-Hans", "ja"],
            "CFBundleDisplayName": "Omni Arrow",
            "CFBundleName": "Omni Arrow",
            "CFBundleIdentifier": "org.omniarrow.desktop",
            "CFBundleExecutable": executable.name,
            "CFBundleIconFile": "OmniArrow.icns",
            "CFBundleInfoDictionaryVersion": "6.0",
            "CFBundleShortVersionString": version,
            "CFBundleVersion": version,
            "CFBundlePackageType": "APPL",
            "LSMinimumSystemVersion": "12.0",
            # A regular foreground app has a Dock entry and a primary window
            # eligible for native full screen. NSStatusItem remains independent.
            "LSUIElement": False,
            "NSHighResolutionCapable": True,
            "NSAppDataUsageDescription": "Read the selected wallpaper image or its matching video to make one still cover. No windows or audio are captured.",
            "NSLocalNetworkUsageDescription": "Connect to computers on the same network to share a keyboard and mouse. Previews are off by default and require separate approval.",
        }
        (contents / "Info.plist").write_bytes(plistlib.dumps(info))
        # This prompt belongs to macOS, which selects it before app preferences
        # are available. Include localized resources before sealing the bundle.
        wallpaper = {
            "en": info["NSAppDataUsageDescription"],
            "zh-Hans": "读取当前壁纸图片或对应的视频文件，生成一张静态封面。不会录制窗口或声音。",
            "ja": "現在の壁紙の画像または対応する動画を読み込み、静止画を1枚作成します。ウインドウや音声は収録しません。",
        }
        for locale, description in {
            "en": info["NSLocalNetworkUsageDescription"],
            "zh-Hans": "连接同一局域网内的电脑，共享键盘和鼠标。壁纸和屏幕预览默认关闭，需要单独授权。",
            "ja": "同じネットワーク内のパソコンとキーボードやマウスを共有します。プレビューは初期状態ではオフで、別途許可が必要です。",
        }.items():
            folder = res / (locale + ".lproj")
            folder.mkdir()
            (folder / "InfoPlist.strings").write_bytes(plistlib.dumps({
                "NSLocalNetworkUsageDescription": description,
                "NSAppDataUsageDescription": wallpaper[locale],
            }, fmt=plistlib.FMT_BINARY))
            shutil.copyfile(ROOT / "docs" / f"quick-start.{locale}.md", folder / "Getting Started.md")
        shutil.copyfile(ROOT / "web/dist-native/omniarrow.icns", res / "OmniArrow.icns")
        shutil.copyfile(ROOT / "LICENSE", res / "LICENSE.txt")
        (res / "THIRD-PARTY-NOTICES.txt").write_bytes(subprocess.check_output(
            [sys.executable, "-X", "utf8", ROOT / "scripts/notices.py", "aarch64-apple-darwin"],
            cwd=ROOT,
        ))
        if signer:
            run(signer, "-C", os.devnull, "macho-universal-create", "--output", executable,
                intel, arm)
        else:
            run("lipo", "-create", intel, arm, "-output", executable)
        executable.chmod(0o755)
        if signer:
            run(signer, "-C", os.devnull, "sign", app)
        else:
            run("codesign", "--force", "--sign", "-", app)
            run("codesign", "--verify", "--strict", "--verbose", app)
            archs = subprocess.check_output(["lipo", "-archs", executable], text=True).split()
            if sorted(archs) != ["arm64", "x86_64"]:
                raise SystemExit("Expected exactly arm64 and x86_64 slices")
        fat = executable.read_bytes()
        if (fat[:8] != struct.pack(">II", 0xcafebabe, 2)
                or {struct.unpack_from(">I", fat, i)[0] for i in (8, 28)}
                != {0x01000007, 0x0100000C}):
            raise SystemExit("Missing universal binary slices")
        if not (contents / "_CodeSignature/CodeResources").is_file():
            raise SystemExit("Missing bundle resource signature")
        if signer:
            verify_adhoc(contents, fat)
        with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as archive:
            for path in [app, *sorted(app.rglob("*"))]:
                path.chmod(0o755 if path.is_dir() or path == executable else 0o644)
                archive.write(path, path.relative_to(tmp))
        with zipfile.ZipFile(output) as archive:
            main = archive.getinfo("Omni Arrow.app/Contents/MacOS/omniarrow")
            if archive.testzip() or not main.external_attr >> 16 & 0o111:
                raise SystemExit("Invalid app archive")
    print(output.name, output.stat().st_size, "bytes")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("arm64", type=Path)
    parser.add_argument("intel", type=Path)
    parser.add_argument("--rcodesign", help="Cross-build using the specified rcodesign executable")
    args = parser.parse_args()
    build(args.arm64.resolve(strict=True), args.intel.resolve(strict=True), args.rcodesign)
