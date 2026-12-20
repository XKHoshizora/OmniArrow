"""Verify a trusted Omni Arrow preview, then optionally sign and notarize on a Mac."""
import argparse
import hashlib
from io import BytesIO
import json
import os
from pathlib import Path
import plistlib
import re
import struct
import subprocess
import sys
import tempfile
import zipfile

APP = "Omni Arrow.app"
BUNDLE_ID = "org.omniarrow.desktop"
EXE = "omniarrow"
PROFILE = "OmniArrow"
HERE = Path(__file__).resolve().parent


def require(condition, reason):
    if not condition:
        raise SystemExit(reason)


def run(*args):
    return subprocess.run(args, check=True, text=True, stdout=subprocess.PIPE).stdout


def default_archive():
    folder = HERE if (HERE / "SHA256SUMS.txt").exists() else HERE.parent / "dist"
    matches = list(folder.glob("OmniArrow-*-macos-universal.zip"))
    require(len(matches) == 1, "请通过 --archive 指定唯一的 macOS 通用预览包。")
    return matches[0]


def inspect_archive(archive):
    """Check the digest and contents before extraction or use of a signing identity."""
    sums = archive.parent / "SHA256SUMS.txt"
    expected = [line.split()[0] for line in sums.read_text("utf-8").splitlines()
                if line.endswith("  " + archive.name)]
    raw = archive.read_bytes()
    digest = hashlib.sha256(raw).hexdigest()
    require(expected == [digest], "原始压缩包与 SHA256SUMS.txt 不一致，已停止。")
    root = APP + "/Contents/"
    files = {root + name for name in (
        "Info.plist", "MacOS/" + EXE, "Resources/OmniArrow.icns",
        "Resources/LICENSE.txt", "Resources/THIRD-PARTY-NOTICES.txt",
        "_CodeSignature/CodeResources",
    )}
    dirs = {APP + "/", root, root + "MacOS/", root + "Resources/", root + "_CodeSignature/"}
    locales = ["en", "zh-Hans", "ja"]
    for locale in locales:
        folder = root + f"Resources/{locale}.lproj/"
        dirs.add(folder)
        files.update({folder + "InfoPlist.strings", folder + "Getting Started.md"})
    with zipfile.ZipFile(BytesIO(raw)) as z:
        entries = z.infolist()
        require(len(set(z.namelist())) == len(entries), "发现重复的 ZIP 路径。")
        require({e.filename for e in entries if not e.is_dir()} == files, "应用包内容不符。")
        for entry in entries:
            kind = (entry.external_attr >> 16) & 0o170000
            require((entry.filename in dirs and kind in (0, 0o040000))
                    or (entry.filename in files and kind in (0, 0o100000)),
                    "应用包包含非预期路径或符号链接。")
        require(z.testzip() is None, "ZIP 校验失败。")
        info = plistlib.loads(z.read(root + "Info.plist"))
        version = info.get("CFBundleShortVersionString", "")
        require(info.get("CFBundleLocalizations") == locales, "缺少本地化声明。")
        for locale in locales:
            folder = root + f"Resources/{locale}.lproj/"
            strings = plistlib.loads(z.read(folder + "InfoPlist.strings"))
            require(bool(strings.get("NSLocalNetworkUsageDescription"))
                    and bool(strings.get("NSAppDataUsageDescription"))
                    and bool(info.get("NSAppDataUsageDescription"))
                    and b"Omni Arrow" in z.read(folder + "Getting Started.md"),
                    "缺少局域网、壁纸文件权限说明或引导文档。")
        require(info.get("CFBundleIdentifier") == BUNDLE_ID
                and info.get("CFBundleExecutable") == EXE
                and info.get("CFBundlePackageType") == "APPL"
                and re.fullmatch(r"\d+\.\d+\.\d+", version)
                and archive.name == f"OmniArrow-{version}-macos-universal.zip",
                "应用标识、版本或可执行文件不匹配。")
        data = z.read(root + "MacOS/" + EXE)
        require(data[:8] == struct.pack(">II", 0xcafebabe, 2)
                and {struct.unpack_from(">I", data, i)[0] for i in (8, 28)}
                == {0x01000007, 0x0100000C}, "通用程序需要同时包含 Intel 和 Apple Silicon。")
    print(f"Omni Arrow {version} · {BUNDLE_ID} · arm64 + x86_64 · SHA-256 通过")
    return version, raw


def signing_identity(selected):
    identities = run("/usr/bin/security", "find-identity", "-v", "-p", "codesigning")
    fingerprints = set(re.findall(
        r'^\s*\d+\)\s+([0-9A-Fa-f]{40})\s+"Developer ID Application: [^"]+"',
        identities, re.MULTILINE))
    if selected:
        fingerprints = {item for item in fingerprints if item.lower() == selected.lower()}
    require(fingerprints, "未找到有效的 Developer ID Application 签名身份。请在 Mac 上检查证书和配套私钥。")
    require(len(fingerprints) == 1, "存在多个身份。请在本地用 --identity 指定所选证书的完整指纹。")
    return fingerprints.pop()


def verify(app):
    # Some Apple lipo versions reject multiple -verify_arch values even for a valid fat file.
    archs = run("/usr/bin/lipo", "-archs", app / "Contents/MacOS" / EXE).split()
    require(sorted(archs) == ["arm64", "x86_64"], "缺少通用应用架构或包含非预期架构。")
    run("/usr/bin/codesign", "--verify", "--strict", "--all-architectures", app)


def process(archive, action, profile, selected):
    version, raw = inspect_archive(archive)
    if sys.platform != "darwin":
        require(action == "check", "正式签名和公证必须在装有 Apple 开发工具的 Mac 上运行此脚本。")
        print("仅完成压缩包离线检查。请在 Mac 上运行 check 检查签名身份。")
        return
    for tool in ("notarytool", "stapler", "lipo"):
        run("/usr/bin/xcrun", "--find", tool)
    suffix = "notarized" if action == "notarize" else "signed"
    output = archive.with_name(f"OmniArrow-{version}-macos-universal-{suffix}.zip")
    if action != "check":
        require(not output.exists(), f"已有成品，请先移走或重命名 {output.name}。")
    with tempfile.TemporaryDirectory(dir=archive.parent) as temp:
        work = Path(temp)
        copy = work / archive.name
        copy.write_bytes(raw)
        app = work / APP
        run("/usr/bin/ditto", "-x", "-k", copy, work)
        verify(app)
        identity = signing_identity(selected)
        print("本机签名身份与开发工具检查通过。尚未验证公证服务凭据。")
        if action == "check":
            return
        run("/usr/bin/codesign", "--force", "--sign", identity, "--options", "runtime",
            "--timestamp", app)
        verify(app)
        signed = work / "signed.zip"
        run("/usr/bin/ditto", "-c", "-k", "--keepParent", app, signed)
        if action == "notarize":
            print("正在将签名后的应用提交 Apple 公证，等待审核结果。", flush=True)
            result = json.loads(run("/usr/bin/xcrun", "notarytool", "submit", signed,
                                    "--keychain-profile", profile, "--wait", "--output-format", "json"))
            print("提交编号", result.get("id", "未知"), "状态", result.get("status", "未知"))
            require(result.get("status") == "Accepted" and result.get("id"),
                    "Apple 未确认通过。请用 notarytool log 查看原因。")
            run("/usr/bin/xcrun", "stapler", "staple", app)
            signed = work / "stapled.zip"
            run("/usr/bin/ditto", "-c", "-k", "--keepParent", app, signed)
        final = work / "verify"
        final.mkdir()
        run("/usr/bin/ditto", "-x", "-k", signed, final)
        verify(final / APP)
        if action == "notarize":
            run("/usr/bin/xcrun", "stapler", "validate", final / APP)
            run("/usr/sbin/spctl", "--assess", "--type", "execute", "--verbose=2", final / APP)
        os.link(signed, output)
        print("已生成", output)
        print("SHA-256", hashlib.sha256(output.read_bytes()).hexdigest())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["check", "sign", "notarize"], nargs="?", default="check",
                        help="check is local. sign requests a timestamp. notarize uploads the signed app to Apple.")
    parser.add_argument("--archive", type=Path, help="Trusted preview ZIP next to SHA256SUMS.txt")
    parser.add_argument("--profile", default=PROFILE, help="Name of an existing notarytool keychain profile")
    parser.add_argument("--identity", help="Local certificate fingerprint if more than one is available")
    args = parser.parse_args()
    try:
        process((args.archive or default_archive()).resolve(strict=True),
                args.action, args.profile, args.identity)
    except subprocess.CalledProcessError as exc:
        raise SystemExit(f"{Path(exc.cmd[0]).name} 失败，退出码 {exc.returncode}。未生成发布包。") from None
    except (OSError, ValueError, zipfile.BadZipFile, plistlib.InvalidFileException, struct.error) as exc:
        raise SystemExit(f"检查或打包失败，已停止。{exc}") from None


if __name__ == "__main__":
    main()
