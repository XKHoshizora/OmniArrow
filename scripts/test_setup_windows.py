"""Windows per-user setup smoke test. Run only on an account without Omni Arrow."""
import ctypes
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import zipfile


def sha(path):
    with path.open("rb") as f:
        return hashlib.file_digest(f, "sha256").hexdigest()


def wait(check):
    end = time.monotonic() + 20
    while time.monotonic() < end:
        if check():
            return
        time.sleep(.1)
    raise AssertionError("Timed out waiting for the installer")


class Account:
    arp = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\OmniArrow"
    login = r"Software\Microsoft\Windows\CurrentVersion\Run"

    def __init__(self, base=None):
        def folder(n):
            value = ctypes.create_unicode_buffer(260)
            if ctypes.windll.shell32.SHGetFolderPathW(None, n, None, 0, value):
                raise OSError("Unable to resolve shell folder")
            return Path(value.value)
        self.base = base or folder(28) / "Programs" / "Omni Arrow"
        self.menu = folder(2) / "Omni Arrow.lnk"
        self.desktop = folder(16) / "Omni Arrow.lnk"
        self.app = self.base / "omniarrow.exe"
        self.uninstaller = self.base / "Uninstall.exe"
        self.paths = self.base, self.menu, self.desktop

    def read(self, name=None, path=arp):
        import winreg
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, path, 0,
                                winreg.KEY_READ | winreg.KEY_WOW64_64KEY) as key:
                return winreg.QueryValueEx(key, name)[0] if name else True
        except FileNotFoundError:
            return None

    def startup(self):
        return self.read("Omni Arrow", self.login)

    def empty(self):
        return not (self.read() or self.startup() is not None
                    or any(os.path.lexists(path) for path in self.paths))

    def preflight(self):
        if not self.empty() or not __debug__:
            raise RuntimeError("Requires a clean test account and Python assertions")

    def check(self, version, executable, desktop=False, startup=False):
        assert self.read("DisplayVersion") == version
        assert self.read("InstallLocation") == str(self.base)
        assert self.read("UninstallString") == f'"{self.uninstaller}"'
        assert self.read("QuietUninstallString") == f'"{self.uninstaller}" /S'
        assert sha(self.app) == executable
        assert self.menu.is_file() and self.uninstaller.is_file()
        assert self.desktop.is_file() == desktop
        assert self.startup() == (f'"{self.app}" --on-login' if startup else None)
        print(f"Verified installed v{version}, menu, desktop={desktop}, sign-in={startup}", flush=True)

    def remove(self, known):
        if self.app.is_file() and sha(self.app) in known and self.uninstaller.is_file():
            if self.read("InstallLocation") != str(self.base):
                raise AssertionError("Unrecognized installation")
            # NSIS relaunches the uninstaller from its temporary directory.
            quiet(self.uninstaller)
            wait(lambda: not self.app.exists() and not self.read() and not self.uninstaller.exists())


def quiet(exe, expected=0, destination=None):
    # NSIS requires an unquoted /D= path at the end of the command line.
    cmd = subprocess.list2cmdline([str(exe), "/S"])
    if destination is not None:
        assert destination.is_absolute() and '"' not in str(destination)
        cmd += " /D=" + str(destination)
    with subprocess.Popen(cmd, creationflags=subprocess.CREATE_NO_WINDOW) as proc:
        print(f"Running {exe.name}, PID {proc.pid}", flush=True)
        try:
            code = proc.wait(90)
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(8)
        assert code == expected, (exe.name, code, expected)


def smoke(setup, archive):
    a = Account()
    a.preflight()
    version = archive.name.split("-")[1]
    with zipfile.ZipFile(archive) as z:
        digest = hashlib.sha256(z.read(archive.stem + "/omniarrow.exe")).hexdigest()
    assert setup.name == archive.stem + "-setup.exe"
    sentinel = None
    try:
        quiet(setup)
        a.check(version, digest)
        with tempfile.NamedTemporaryFile(dir=a.base, prefix="qa-", delete=False) as f:
            sentinel = Path(f.name)
            f.write(b"keep")
        quiet(setup)
        a.check(version, digest)
        a.remove({digest})
        assert sentinel.read_bytes() == b"keep"
        print("Uninstall preserved an unrelated file", flush=True)
    finally:
        a.remove({digest})
        if sentinel and sentinel.is_file() and sentinel.read_bytes() == b"keep":
            sentinel.unlink()
            a.base.rmdir()  # empty only
    wait(a.empty)
    print("No registration, install folder, startup or shortcut remains", flush=True)
    # Confirm real on-disk ownership, including when setup is noninteractive.
    with tempfile.TemporaryDirectory(prefix="Omni Arrow QA ") as parent:
        folder = Path(parent).resolve() / "应用 アプリ" / "Omni Arrow"
        custom = Account(folder)
        custom.preflight()
        try:
            folder.mkdir(parents=True)
            marker = folder / "keep.txt"
            marker.write_bytes(b"unrelated")
            quiet(setup, 1638, folder)
            assert a.empty() and list(folder.iterdir()) == [marker]
            assert marker.read_bytes() == b"unrelated"
            marker.unlink()
            quiet(setup, destination=folder)
            custom.check(version, digest)
            with custom.app.open("rb"):
                quiet(setup, 32)
            custom.check(version, digest)
            quiet(setup)  # A repair follows the registered custom location.
            custom.check(version, digest)
            assert not a.base.exists()
        finally:
            custom.remove({digest})
            a.remove({digest})
        wait(custom.empty)
        wait(a.empty)
        print("Custom location, occupied folder and in-use program checked", flush=True)


if __name__ == "__main__":
    smoke(*(Path(p).resolve(strict=True) for p in sys.argv[1:]))
