"""Audit Windows test leftovers. Only accepted platforms may retire verified artifacts."""
from argparse import ArgumentParser
import hashlib
import os
from pathlib import Path
import re
import stat
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[1]
VERSION = r"(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)"
PLATFORMS = {
    "windows": ("omniarrow.exe", "OmniArrow-{}-windows-x64.zip", "OmniArrow-{}-windows-x64-setup.exe"),
    "macos": ("OmniArrow-{}-macos-universal-notarized.dmg", "OmniArrow-{}-macos-universal-notarized.zip"),
    **{"linux-" + cpu: ("OmniArrow-{}-linux-" + cpu + ".tar.gz", "omniarrow_{}_" + deb + ".deb")
       for cpu, deb in (("x64", "amd64"), ("arm64", "arm64"), ("armv7hf", "armhf"))},
}
PREVIEW = ("OmniArrow-{}-macos-universal.zip", "OmniArrow-{}-macos-universal-preview.dmg")
STAGES = re.compile(r"(?:target/(?:qa-\d{3,}(?:/(?:release|verified))?|desktop|live-test(?:/pre-final-dist)?|browser-tests|previous-releases/\d+\.\d+\.\d+(?:-macos-preview)?)|dist)")


def plain(path):
    info = path.lstat()
    return not (stat.S_ISLNK(info.st_mode) or getattr(info, "st_file_attributes", 0) & 1024)


def digest(path):
    if not plain(path) or not path.is_file():
        raise ValueError(f"not a regular file {path.name}")
    with path.open("rb") as src:
        return hashlib.file_digest(src, "sha256").hexdigest()


def manifest(folder):
    file = folder / "SHA256SUMS.txt"
    if not plain(file) or file.stat().st_size > 128 * 1024:
        raise ValueError("invalid manifest")
    result = {}
    for line in file.read_text("utf-8-sig").splitlines():
        m = re.fullmatch(r"([a-fA-F0-9]{64})  ([A-Za-z0-9_.-]+)", line)
        if not m or m[2].lower() in {s.lower() for s in result}:
            raise ValueError("ambiguous manifest entry")
        result[m[2]] = m[1].lower()
    if not result:
        raise ValueError("empty manifest")
    return result


def version(v):
    return tuple(map(int, v.split(".")))


def classify(name):
    for platform, patterns in PLATFORMS.items():
        for fmt in patterns:
            if "{}" in fmt and (m := re.fullmatch(re.escape(fmt).replace(r"\{\}", f"({VERSION})"), name)):
                return platform, m[1], False
    for fmt in PREVIEW:
        if m := re.fullmatch(re.escape(fmt).replace(r"\{\}", f"({VERSION})"), name):
            return "macos", m[1], True
    return None


def audit(root, accepted):
    dist = root / "dist"
    if not plain(dist):
        raise ValueError("linked dist")
    hashes = manifest(dist)
    for name, expected in hashes.items():
        if digest(dist / name) != expected:
            raise ValueError(f"checksum mismatch {name}")
    verified = {}
    for platform, patterns in PLATFORMS.items():
        found = {v for n in hashes if (k := classify(n)) and k[0] == platform and not k[2] for v in [k[1]]}
        if len(found) == 1:
            v = found.pop()
            if platform == "windows" and version(v) < (0, 8, 0):
                patterns = patterns[:2]  # These releases only shipped a portable build.
            if all(fmt.format(v) in hashes for fmt in patterns):
                verified[platform] = v
    if any(verified.get(p) != v for p, v in accepted.items()):
        raise ValueError("accepted versions must match complete, independently verified packages")
    if "windows" in verified:
        archive = PLATFORMS["windows"][1].format(verified["windows"])
        with zipfile.ZipFile(dist / archive) as z:
            member = Path(archive).stem + "/omniarrow.exe"
            if z.namelist().count(member) != 1:
                raise ValueError("ambiguous executable")
            with z.open(member) as exe:
                if hashlib.file_digest(exe, "sha256").hexdigest() != hashes["omniarrow.exe"]:
                    raise ValueError("Windows executable differs from ZIP")
    candidates, review = {}, []
    # Never follow a link, traverse a user's home, or touch build caches.
    def visit(folder):
        for f in folder.iterdir():
            rel = f.relative_to(root).as_posix()
            if not plain(f):
                review.append(rel)
            elif f.is_dir():
                if rel in ("target/previous-releases",) or STAGES.fullmatch(rel):
                    yield from visit(f)
                elif folder.name == "target" and f.name.startswith("macos-"):
                    review.append(rel)
            elif f.suffix.lower() in (".exe", ".msi", ".zip", ".dmg", ".gz", ".deb", ".old"):
                yield f

    for folder in (dist, root / "target"):
        if not folder.exists():
            continue
        if not plain(folder):
            raise ValueError("linked staging directory")
        for f in visit(folder):
            if f.parent == dist and f.name in hashes:
                continue
            n = f.name
            rel = f.relative_to(root).as_posix()
            if n.endswith("-source.zip") or n.startswith("SHA256SUMS"):
                continue
            item = classify(n)
            old = {}
            try:
                old = manifest(f.parent)
            except FileNotFoundError:
                pass
            except ValueError:
                review.append(rel)
                continue
            if n == "omniarrow.exe":
                if hashes.get(n) == digest(f) and "windows" in verified:
                    item = ("windows", verified["windows"], False)
                elif old.get(n) == digest(f):
                    matches = {c for k in old if (c := classify(k)) and c[0] == "windows"}
                    if len(matches) == 1:
                        item = matches.pop()
            if not item or not STAGES.fullmatch(f.parent.relative_to(root).as_posix()):
                review.append(rel)
                continue
            platform, v, preview = item
            current = accepted.get(platform)
            if current and version(v) <= version(current):
                sha = digest(f)
                if (hashes.get(n) == sha and v == current) or (
                    (version(v) < version(current) or preview) and old.get(n) == sha
                ):
                    candidates[rel] = sha
                    continue
            review.append(rel)
    return hashes, verified, candidates, review


def recycle(file):
    # Use a native Recycle Bin provider only. No unlink or permanent-delete fallback.
    if sys.platform != "win32":
        raise RuntimeError("application requires Windows")
    from send2trash import send2trash
    send2trash(str(file))


def apply(root, accepted, plan, recycle_one=recycle):
    if not accepted or audit(root, accepted) != plan:
        raise ValueError("missing acceptance or files changed during review")
    for rel, sha in plan[2].items():
        path = root / rel
        if (path.resolve(strict=True) != path or not path.is_relative_to(root)
                or path.stat().st_nlink != 1 or digest(path) != sha):
            raise ValueError(f"changed or linked file {rel}")
        if sys.platform == "win32":
            # A mapped executable or in-use file must be left alone.
            import ctypes as ct
            from ctypes import wintypes as w
            k = ct.WinDLL("kernel32", use_last_error=True)
            k.CreateFileW.argtypes = [w.LPCWSTR,w.DWORD,w.DWORD,w.LPVOID,w.DWORD,w.DWORD,w.HANDLE]
            k.CreateFileW.restype = w.HANDLE
            handle = k.CreateFileW(str(path), 0x40000000, 0, None, 3, 0, None)
            if handle == w.HANDLE(-1).value:
                print("BUSY", rel)
                continue
            k.CloseHandle(w.HANDLE(handle))
        recycle_one(path)


def main():
    arg = ArgumentParser(description=__doc__)
    arg.add_argument("--accepted", action="append", default=[], metavar="PLATFORM=VERSION")
    arg.add_argument("--apply", action="store_true")
    opts = arg.parse_args()
    approved = {}
    for entry in opts.accepted:
        p, _, v = entry.partition("=")
        if p not in PLATFORMS or p in approved or not re.fullmatch(VERSION, v):
            arg.error("invalid or duplicate platform acceptance")
        approved[p] = v
    plan = audit(ROOT, approved)
    print("CHECKED", len(plan[0]), plan[1])
    print("PLAN", len(plan[2]), "REVIEW", len(plan[3]))
    for rel in plan[2]:
        print("RECYCLE" if opts.apply else "WOULD RECYCLE", rel)
    for rel in plan[3]:
        print("KEEP / REVIEW", rel)
    if opts.apply:
        apply(ROOT, approved, plan)
        after = audit(ROOT, approved)
        print("RECHECKED", len(after[0]), "REMAINING", len(after[2]), "REVIEW", len(after[3]))
        if after[2]:
            return 2
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, RuntimeError, ImportError, zipfile.BadZipFile) as err:
        sys.exit(f"Preserved unverified files. {err}")
