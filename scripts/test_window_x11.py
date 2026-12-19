"""Run inside xvfb-run on a private display with no window manager."""
from pathlib import Path
import os
import subprocess
import sys
import tempfile
import time


def windows():
    listing = subprocess.check_output(["xwininfo", "-root", "-tree"], text=True)
    return [line.split()[0] for line in listing.splitlines() if '"Omni Arrow"' in line]


def check(exe):
    with tempfile.TemporaryDirectory(prefix="oa-x11-") as cfg:
        cmd = [exe, "--config-dir", cfg]
        app = subprocess.Popen(cmd)
        try:
            for _ in range(100):
                assert app.poll() is None, "Window failed to start"
                found = windows()
                if found:
                    break
                time.sleep(0.15)
            assert len(found) == 1, found
            window = found[0]
            for _ in range(50):
                data = subprocess.check_output(["xwininfo", "-id", window], text=True)
                if "IsViewable" in data:
                    break
                time.sleep(0.1)
            assert "IsViewable" in data
            subprocess.run(cmd, check=True, timeout=5)
            time.sleep(0.7)
            assert app.poll() is None and windows() == found
            assert not (Path(cfg) / "reopen.request").exists()
            pid = Path("/proc") / str(app.pid)
            owned = {os.readlink(entry) for entry in (pid / "fd").iterdir()}
            for table in ("tcp", "tcp6"):
                for line in (pid / "net" / table).read_text().splitlines()[1:]:
                    fields = line.split()
                    assert fields[3] != "0A" or f"socket:[{fields[9]}]" not in owned
            print("Native X11 window visible, single instance, no TCP listener")
        finally:
            if app.poll() is None:
                app.terminate()
                app.wait(timeout=8)


if __name__ == "__main__":
    check(Path(sys.argv[1]).resolve(strict=True))
