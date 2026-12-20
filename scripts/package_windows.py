"""Pack the exact tested portable EXE into the per-user Windows installer."""
import argparse
import hashlib
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import tomllib
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def build(archive, output=None):
    version = tomllib.loads((ROOT / "Cargo.toml").read_text("utf8"))["package"]["version"]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("Expected a three-part release version")
    stem = f"OmniArrow-{version}-windows-x64"
    if archive.name != f"{stem}.zip":
        raise ValueError("Portable archive version or architecture does not match")
    compiler = shutil.which("makensis")
    if not compiler:
        raise RuntimeError("Add the NSIS 3 compiler (makensis) to PATH")
    dest = output or archive.parent
    dest.mkdir(parents=True, exist_ok=True)
    installer = dest / f"{stem}-setup.exe"
    with tempfile.TemporaryDirectory(prefix="omniarrow-setup-", dir=dest) as folder:
        stage = Path(folder)
        with zipfile.ZipFile(archive) as z:
            for file in ("omniarrow.exe", "LICENSE", "THIRD-PARTY-NOTICES.txt"):
                member = f"{stem}/{file}"
                if z.namelist().count(member) != 1:
                    raise ValueError(f"Expected one copy of {file}")
                content = z.read(member)
                if file.endswith(".exe"):
                    if not content.startswith(b"MZ") or len(content) < 1024:
                        raise ValueError("Not a Windows executable")
                    digest = hashlib.sha256(content).hexdigest()
                (stage / file).write_bytes(content)
        shutil.copyfile(ROOT / "web/dist-native/omniarrow.ico", stage / "omniarrow.ico")
        shutil.copyfile(ROOT / "scripts/windows.nsi", stage / "windows.nsi")
        prefix = "/" if Path(compiler).suffix.lower() == ".exe" else "-"
        subprocess.run([compiler, prefix + "V2", prefix + "WX", prefix + "DVERSION=" + version,
                        "windows.nsi"], cwd=stage, check=True)
        (stage / installer.name).replace(installer)
    print(installer.name, "payload SHA-256", digest)
    return installer


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    build(args.archive, args.out)
