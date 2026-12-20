"""Bundle the approved universal ZIP and the maintainer tools without any credentials."""
import argparse
import hashlib
from io import BytesIO
from pathlib import Path
import zipfile

from dmg_layout import brand_file
from release_macos import HERE, default_archive, inspect_archive, require


def make_kit(archive, destination):
    version, raw = inspect_archive(archive)
    filename = f"OmniArrow-{version}-mac-signing-kit-v3"
    destination.mkdir(parents=True, exist_ok=True)
    output = destination / (filename + ".zip")
    files = {
        archive.name: raw,
        "SHA256SUMS.txt": f"{hashlib.sha256(raw).hexdigest()}  {archive.name}\n".encode(),
        "README.zh-CN.md": (HERE.parent / "docs/macos-release.zh-CN.md").read_bytes(),
        "brand.rgba": brand_file().read_bytes(),
    }
    for name in ("release_macos.py", "package_dmg.py", "Setup-OmniArrow.command", "smoke.py",
                 "dmg_layout.py", "dmg_background.swift", "requirements-dmg.txt"):
        files[name] = (HERE / name).read_bytes()
    bundle = BytesIO()
    with zipfile.ZipFile(bundle, "w") as z:
        for name, data in files.items():
            entry = zipfile.ZipInfo(f"{filename}/{name}")
            entry.create_system = 3
            entry.external_attr = (0o100700 if name.endswith(".command") else 0o100644) << 16
            z.writestr(entry, data, compress_type=zipfile.ZIP_DEFLATED)
    with zipfile.ZipFile(bundle) as z:
        require(z.testzip() is None, "Corrupt maintainer kit")
    content = bundle.getvalue()
    if output.exists():
        require(output.read_bytes() == content, "Different kit already exists. Choose another --out.")
    else:
        with output.open("xb") as file:
            file.write(content)
    print(output, "SHA-256", hashlib.sha256(content).hexdigest())
    return output


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path)
    parser.add_argument("--out", type=Path, default=HERE.parent / "target")
    args = parser.parse_args()
    make_kit(args.archive or default_archive(), args.out)
