"""Bound the lifetime of explicitly owned build data, never the checkout or dist."""
import contextlib
import os
from pathlib import Path
import re
import shutil
import stat
import sys
import tempfile
import time

GIB = 1 << 30
LIMIT = 10 * GIB
MAX_AGE = 14 * 86400
KINDS = ("dev", "linux", "windows", "web", "zig")
OWNER = ".omniarrow-build-cache-v1"
RUN = re.compile(r"run-[a-z0-9_]{8}")


def plain(path):
    """Refuse aliases, including a link in an intermediate component."""
    if not path.is_absolute() or path.resolve() != path or path.is_symlink():
        raise ValueError(f"Unsafe build path: {path}")
    if os.name == "nt":
        for parent in (path, *path.parents):
            if os.path.lexists(parent) and parent.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:
                raise ValueError(f"Reparse point in build path: {parent}")
    return path


def usage(path, *, strict=False):
    """Allocated bytes. Count hard-linked Cargo outputs just once."""
    def report(error):
        raise error

    seen = set()
    total = 0
    for parent, dirs, files in os.walk(plain(path), onerror=report, followlinks=False):
        for name in dirs + files:
            try:
                item = (Path(parent) / name).lstat()
            except FileNotFoundError:
                continue
            if (sys.platform == "darwin" and stat.S_ISDIR(item.st_mode)
                    and os.path.ismount(Path(parent) / name)):
                raise ValueError(f"Preserved mount in {path.name}")
            if strict and (not (stat.S_ISREG(item.st_mode) or stat.S_ISDIR(item.st_mode))
                           or getattr(item, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT):
                raise ValueError(f"Unmanaged entry in {path.name}")
            if (strict and os.name == "nt" and stat.S_ISREG(item.st_mode)
                    and item.st_nlink != 1 and item.st_file_attributes & stat.FILE_ATTRIBUTE_READONLY):
                raise ValueError(f"Shared read-only file in {path.name}")
            key = (item.st_dev, item.st_ino)
            if key not in seen:
                seen.add(key)
                total += item.st_blocks * 512 if hasattr(item, "st_blocks") else item.st_size
    return total


def _readonly_leaf(root, file, error):
    """Retry DELETE for one owned NTFS leaf without changing file attributes."""
    if os.name != "nt" or getattr(error, "winerror", None) != 5:
        raise error
    import _winapi
    import ctypes as ct
    from ctypes import wintypes as w
    import msvcrt

    file = plain(Path(file))
    info = file.lstat()
    if (not file.is_relative_to(root) or not stat.S_ISREG(info.st_mode)
            or info.st_nlink != 1 or not info.st_file_attributes & stat.FILE_ATTRIBUTE_READONLY):
        raise error
    # DELETE | FILE_READ_ATTRIBUTES, no sharing, OPEN_EXISTING,
    # FILE_FLAG_OPEN_REPARSE_POINT. A busy file stays tagged for a later run.
    handle = _winapi.CreateFile(str(file), 0x10080, 0, 0, 3, 0x00200000, 0)
    try:
        fd = msvcrt.open_osfhandle(handle, os.O_RDONLY | os.O_BINARY)
    except BaseException:
        _winapi.CloseHandle(handle)
        raise
    try:
        opened = os.fstat(fd)
        if (not os.path.samestat(info, opened) or opened.st_nlink != 1
                or not stat.S_ISREG(opened.st_mode)
                or opened.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT):
            raise error
        dispose = ct.WinDLL("kernel32", use_last_error=True).SetFileInformationByHandle
        dispose.argtypes = [w.HANDLE, ct.c_int, w.LPVOID, w.DWORD]
        dispose.restype = w.BOOL
        # FileDispositionInfoEx: DELETE | IGNORE_READONLY_ATTRIBUTE. Unlike
        # chmod + unlink this never changes a surviving copy or another link.
        flags = w.DWORD(0x11)
        if not dispose(handle, 21, ct.byref(flags), ct.sizeof(flags)):
            raise ct.WinError(ct.get_last_error())
    finally:
        os.close(fd)


def _remove_child(root, child):
    if os.name == "nt":
        plain(child)
    if not child.is_dir() or child.is_symlink():
        try:
            child.unlink()
        except PermissionError as error:
            _readonly_leaf(root, child, error)
        return
    if os.name != "nt":
        shutil.rmtree(child)
        return

    def failed(func, file, error):
        if func not in (os.unlink, os.remove):
            raise error
        _readonly_leaf(root, file, error)

    if sys.version_info >= (3, 12):
        shutil.rmtree(child, onexc=failed)
    else:
        shutil.rmtree(child, onerror=lambda f, p, exc: failed(f, p, exc[1]))


def _lock(path):
    if os.path.lexists(path) and (not path.is_file() or path.stat().st_nlink != 1):
        raise ValueError("Unexpected build lock")
    if os.name == "nt":
        # A no-sharing handle can travel with the child process. Killing its
        # launcher must not let a second launcher evict the running build.
        import ctypes as ct
        from ctypes import wintypes as w
        import msvcrt
        kernel = ct.WinDLL("kernel32", use_last_error=True)
        kernel.CreateFileW.argtypes = [w.LPCWSTR, w.DWORD, w.DWORD, w.LPVOID, w.DWORD, w.DWORD, w.HANDLE]
        kernel.CreateFileW.restype = w.HANDLE
        handle = kernel.CreateFileW(str(path), 0xC0000000, 0, None, 4, 0x00200000, None)
        if handle == w.HANDLE(-1).value:
            if ct.get_last_error() == 32:
                raise BlockingIOError("Build cache in use")
            raise ct.WinError(ct.get_last_error())
        try:
            fd = msvcrt.open_osfhandle(handle, os.O_RDWR | os.O_BINARY)
        except BaseException:
            kernel.CloseHandle(w.HANDLE(handle))
            raise
        return os.fdopen(fd, "r+b")
    import fcntl
    lock = path.open("a+b")
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        return lock
    except BaseException:
        lock.close()
        raise


class Busy(RuntimeError):
    pass


class BuildCache:
    """One lock covers pruning, commands and clean-up, including interrupted runs."""

    def __init__(self, root, *, local=False):
        self.root = plain(root)
        self.local = local
        self.kinds = ("debug", "release") if local else KINDS
        self.lock_fd = None

    @contextlib.contextmanager
    def session(self, *, wait_seconds=0):
        if self.lock_fd is not None:
            raise RuntimeError("Build cache already locked.")
        self.root.mkdir(mode=0o700, parents=True, exist_ok=True)
        if self.root.is_mount():
            raise ValueError("Refusing a mounted build cache")
        deadline = time.monotonic() + wait_seconds
        while True:
            try:
                handle = _lock(plain(self.root / ".lock"))
                break
            except BlockingIOError as exc:
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise Busy("An Omni Arrow build is already using the cache.") from exc
                time.sleep(min(0.05, remaining))
        with handle as lock:
            self.lock_fd = lock.fileno()
            try:
                yield self
            finally:
                self.lock_fd = None

    def _require_lock(self):
        if self.lock_fd is None:
            raise RuntimeError("Build cache is not locked.")

    def _check(self, path):
        self._require_lock()
        if (path.name not in self.kinds and not RUN.fullmatch(path.name) or
                plain(path).parent != self.root or not path.is_dir() or path.is_mount()
                or (os.name != "nt" and path.stat().st_uid != os.getuid())):
            raise ValueError(f"Unexpected build directory: {path}")
        marker = plain(path / OWNER)
        if (not marker.is_file() or marker.stat().st_nlink != 1 or
                (os.name != "nt" and marker.stat().st_uid != os.getuid()) or
                marker.stat().st_size != len(path.name) or marker.read_bytes() != path.name.encode()):
            raise ValueError(f"Unknown directory, preserved: {path}")
        if self.local and path.name in self.kinds:
            if any(f.name not in (OWNER, "cargo") for f in path.iterdir()):
                raise ValueError(f"Unknown files in {path.name}, preserved")
            plain(path / "cargo")
        if sys.platform != "linux":
            return
        with open("/proc/self/mountinfo", encoding="utf-8", errors="surrogateescape") as mounts:
            for line in mounts:
                mount = Path(line.split()[4].replace(r"\040", " ").replace(r"\134", "\\"))
                if mount.is_relative_to(path):
                    raise ValueError(f"Preserved mount at {mount}")

    def _remove(self, path):
        self._check(path)
        if os.name == "nt" or self.local and (sys.platform != "linux" or path.name in self.kinds):
            # In particular do not descend through Windows junctions, even
            # when an interrupted child left one inside a scratch directory.
            usage(path, strict=os.name == "nt" or path.name in self.kinds)
        if os.name != "nt" and not shutil.rmtree.avoids_symlink_attacks:
            raise RuntimeError("Safe directory removal is unavailable.")
        # Keep the owner tag until the last file is gone. A locked file or
        # interrupted removal can then be retried on the next run.
        for child in list(path.iterdir()):
            if child.name != OWNER:
                _remove_child(path, child)
        (path / OWNER).unlink()
        path.rmdir()

    def slot(self, kind, *, touch=True):
        self._require_lock()
        if kind not in self.kinds:
            raise ValueError("Unknown cache kind")
        path = plain(self.root / kind)
        if not path.exists():
            path.mkdir(mode=0o700)
            (path / OWNER).write_text(kind)
        self._check(path)
        if touch:
            (path / OWNER).touch()
        return path

    @contextlib.contextmanager
    def work(self):
        self._require_lock()
        path = Path(tempfile.mkdtemp(dir=self.root, prefix="run-"))
        (path / OWNER).write_text(path.name)
        try:
            yield path
        finally:
            self._remove(path)

    def prune(self, *, apply=False, limit=LIMIT, now=None):
        self._require_lock()
        now = time.time() if now is None else now
        items, preserved = [], []
        for path in self.root.iterdir():
            if path.name == ".lock":
                continue
            is_run = RUN.fullmatch(path.name)
            if path.name not in self.kinds and not is_run:
                preserved.append(path.name)
                continue
            try:
                self._check(path)
                # A disposable POSIX test tree may contain an X11 socket or
                # a symlink. The fd-based remover unlinks those leaves only.
                size = usage(path, strict=os.name == "nt" or (self.local and not is_run))
            except (ValueError, OSError):
                preserved.append(path.name)
                continue
            last = (path / OWNER).stat().st_mtime
            items.append((not is_run, last, path, size))
        total = sum(item[3] for item in items)
        plan = []
        remaining = total
        partial = 0
        for cache, last, path, size in sorted(items):
            if cache and now - last < MAX_AGE and remaining <= limit:
                continue
            reason = "abandoned" if not cache else ("expired" if now - last >= MAX_AGE else "quota")
            if apply:
                try:
                    self._remove(path)
                except PermissionError:
                    if cache or os.name != "nt":
                        raise
                    # A child may still hold a file from an interrupted run.
                    # Don't block independent new runs or count these bytes
                    # against the quota for the compiler slots.
                    preserved.append(path.name)
                    try:
                        partial += size - usage(path, strict=True)
                    except (ValueError, OSError):
                        pass  # An unmeasurable tree retains its original estimate.
                    remaining -= size
                    continue
            plan.append({"slot": path.name, "reason": reason, "bytes": size})
            remaining -= size
        return {"apply": apply, "before": total, "after": total - partial - sum(p["bytes"] for p in plan) if apply else total,
                "slots_before": {p.name: size for _, _, p, size in items},
                "plan": plan, "preserved": sorted(preserved)}
