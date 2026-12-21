"""Package a local desktop build after validating its embedded console."""
import argparse
from io import BytesIO
import os
from pathlib import Path
import posixpath
import re
import struct
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TARGETS = {
    "x86_64-pc-windows-msvc": "windows-x64",
    "x86_64-pc-windows-gnu": "windows-x64",
    "x86_64-unknown-linux-gnu": "linux-x64",
    "aarch64-unknown-linux-gnu": "linux-arm64",
    "armv7-unknown-linux-gnueabihf": "linux-armv7hf",
    "aarch64-apple-darwin": "macos-arm64",
    "x86_64-apple-darwin": "macos-x64",
}

LINUX_ARCH = {
    # Debian architecture, ELF class, e_machine
    "linux-x64": ("amd64", 2, 62),
    "linux-arm64": ("arm64", 2, 183),
    "linux-armv7hf": ("armhf", 1, 40),
}


def check_binary(target, binary):
    label = TARGETS[target]
    if label in LINUX_ARCH:
        _, bits, machine = LINUX_ARCH[label]
        if (len(binary) < 64 or binary[:6] != b"\x7fELF" + bytes([bits, 1])
                or struct.unpack_from("<H", binary, 18)[0] != machine):
            raise SystemExit(f"ELF architecture does not match {label}")
        if bits == 1 and not struct.unpack_from("<I", binary, 36)[0] & 0x400:
            raise SystemExit("Expected an ARM hard-float binary")
    elif label.startswith("macos"):
        cpu = 0x0100000C if label == "macos-arm64" else 0x01000007
        if binary[:8] != struct.pack("<II", 0xFEEDFACF, cpu):
            raise SystemExit(f"Mach-O architecture does not match {label}")
    elif label == "windows-x64":
        pe = int.from_bytes(binary[60:64], "little")
        if (binary[:2] != b"MZ" or binary[pe:pe + 6] != b"PE\0\0\x64\x86"
                or binary[pe + 92:pe + 94] != b"\x02\x00"):
            raise SystemExit("Expected a Windows x64 GUI executable")
    ui = ROOT / "web/dist"
    assets = sorted(f for f in ui.rglob("*") if f.is_file())
    if ui / "index.html" not in assets:
        raise SystemExit("Build the console first.")
    assets.extend(ROOT / "web/dist-native" / name for name in ["symbols.rgba", "brand.rgba", "omniarrow.png"])
    assets.extend(ROOT / "locales/fonts" / name for name in ["SC.ttf", "JP.ttf"])
    for asset in assets:
        if asset.read_bytes() not in binary:
            raise SystemExit(f"Missing or stale embedded asset: {asset.name}")
    return len(assets)


def debian(dest, version, label, files):
    arch = LINUX_ARCH[label][0]
    out = dest / f"omniarrow_{version}_{arch}.deb"
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp) / "package"
        root.mkdir()

        def put(name, data, mode=0o644):
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            path.chmod(mode)

        put("usr/bin/omniarrow", files["omniarrow"], 0o755)
        put("usr/share/applications/omniarrow.desktop",
            (ROOT / "scripts/omniarrow.desktop").read_bytes())
        put("usr/share/icons/hicolor/256x256/apps/omniarrow.png",
            (ROOT / "web/dist-native/omniarrow.png").read_bytes())
        put("usr/share/doc/omniarrow/copyright",
            files["LICENSE"] + b"\n" + files["THIRD-PARTY-NOTICES.txt"])
        for name, data in files.items():
            # Mirror the offline guide and all of its assets, regardless of extension.
            if name not in {"omniarrow", "THIRD-PARTY-NOTICES.txt"}:
                put("usr/share/doc/omniarrow/" + name, data)
        control = f"""Package: omniarrow
Version: {version}
Architecture: {arch}
Section: utils
Priority: optional
Maintainer: Omni Arrow contributors
Depends: libc6 (>= 2.28), libgcc-s1 | libgcc1, libx11-6, libxcursor1, libxrandr2, libxi6, libxkbcommon0, libxkbcommon-x11-0, libgl1, libegl1
Recommends: xdg-utils, fonts-noto-cjk | fonts-wqy-microhei | fonts-droid-fallback
Description: Share a keyboard and mouse between LAN desktops
 Host or receive input using a graphical X11 desktop.
"""
        put("DEBIAN/control", control.encode())
        # A private build umask must not make the installed directories private.
        # The enclosing temporary directory stays accessible only to the builder.
        for directory, _, _ in os.walk(root):
            Path(directory).chmod(0o755)
        subprocess.run(["dpkg-deb", "--root-owner-group", "-Zxz", "--build", root, out], check=True)


def packaged_docs(files, version):
    """Keep bundled pages offline and point source-only references to the release tag."""
    for name, data in files.items():
        if not name.endswith(".md"):
            continue

        def resolve(link):
            path, anchor = link.groups()
            dest = posixpath.normpath(posixpath.join(posixpath.dirname(name), path))
            if dest in files:
                return link.group(0)
            if dest.startswith(("../", "/")) or not (ROOT / dest).is_file():
                raise ValueError(f"Missing link in {name}: {dest}")
            return f"](https://github.com/XKHoshizora/OmniArrow/blob/v{version}/{dest}{anchor})"

        files[name] = re.sub(r"\]\(([\w./-]+)(#[^)]*|)\)", resolve, data.decode("utf-8")).encode()


def documentation(version):
    """Load the same offline help for Windows and all three Linux architectures."""
    files = {}
    for doc in ["README.md", "README.zh-CN.md", "LICENSE", "SECURITY.md", "CONTRIBUTING.md", "AGENTS.md",
                "docs/README.en.md", "docs/README.ja.md", "docs/architecture.md", "docs/windows.md",
                "docs/quick-start.en.md", "docs/quick-start.zh-Hans.md", "docs/quick-start.ja.md",
                "docs/guide.zh.png", "docs/guide.en.png", "docs/guide.ja.png", "docs/console.png",
                "docs/console.en.png", "docs/console.ja.png", "docs/troubleshooting.md",
                "docs/macos-release.zh-CN.md", "docs/updates.md", "docs/updates.png",
                "docs/updates.zh-Hans.png", "docs/updates.ja.png", "docs/screen-row.png",
                "web/public/cursor.svg", "docs/desk.svg", "docs/desk-still.svg", "docs/mac-install.png",
                "docs/link-breathe.svg", "docs/link-breathe-still.svg", "docs/link-still.svg",
                "docs/link-traffic.svg", "docs/link-traffic-still.svg",
                "docs/pairing.svg", "docs/get-windows.svg", "docs/get-macos.svg", "docs/get-linux.svg",
                "locales/README.md", "locales/fonts/OFL.txt",
                "docs/board-demo.gif", "docs/desktop-dark.png", "docs/close-window.png", "docs/device-views.png",
                "docs/connection-code.png", "docs/create-invite.png",
                "docs/sharing.png", "docs/sharing-manager.png", "docs/settings-devices.png",
                "docs/network-options.png", "docs/settings-dark.png", "docs/network.png", "docs/tray.png",
                "docs/view-options.png", "docs/view-invitation.png",
                "docs/view-oneway.png", "docs/view-confirm.png", "docs/view-covers.png"]:
        files[doc] = (ROOT / doc).read_bytes()
    packaged_docs(files, version)
    return files


def package(target, path, deb=False):
    binary = path.read_bytes()
    asset_count = check_binary(target, binary)
    version = tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))["package"]["version"]
    dest = ROOT / "dist"
    dest.mkdir(exist_ok=True)
    label = TARGETS[target]
    if deb and label not in LINUX_ARCH:
        raise SystemExit("Debian packages require a Linux build")
    name = f"OmniArrow-{version}-{label}"
    windows = label.startswith("windows")
    files = {"omniarrow.exe" if windows else "omniarrow": binary}
    files.update(documentation(version))
    files["THIRD-PARTY-NOTICES.txt"] = subprocess.check_output(
        [sys.executable, "-X", "utf8", ROOT / "scripts/notices.py", target], cwd=ROOT
    )
    output = dest / (name + (".zip" if windows else ".tar.gz"))
    if windows:
        with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as archive:
            for key, data in files.items():
                archive.writestr(f"{name}/{key}", data)
    else:
        with tarfile.open(output, "w:gz") as archive:
            for key, data in files.items():
                info = tarfile.TarInfo(f"{name}/{key}")
                info.size = len(data)
                info.mode = 0o755 if key == "omniarrow" else 0o644
                archive.addfile(info, BytesIO(data))
    print(f"{output.name}   {output.stat().st_size} bytes   {asset_count} embedded assets verified")
    if deb:
        debian(dest, version, label, files)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=TARGETS)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--deb", action="store_true", help="Also build a Debian desktop package")
    args = parser.parse_args()
    package(args.target, args.binary, args.deb)
