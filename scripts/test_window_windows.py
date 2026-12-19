"""Exercise WM_CLOSE and single-instance restore on a private test profile."""
import ctypes as c
from ctypes import wintypes as w
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def wait(condition, description):
    start = time.monotonic()
    while time.monotonic() - start < 12:
        if result := condition():
            return result
        time.sleep(0.1)
    raise AssertionError(description)


def check_background_idle(proc):
    # GetProcessTimes counts 100 ns units across all the threads in our test app.
    kernel = c.WinDLL("kernel32", use_last_error=True)
    kernel.GetProcessTimes.argtypes = [w.HANDLE] + [c.POINTER(w.FILETIME)] * 4

    def cpu_seconds():
        timestamps = [w.FILETIME() for _ in range(4)]
        if not kernel.GetProcessTimes(int(proc._handle), *(c.byref(t) for t in timestamps)):
            raise c.WinError(c.get_last_error())
        return sum((t.dwHighDateTime << 32) | t.dwLowDateTime for t in timestamps[2:]) / 1e7

    time.sleep(0.6)
    start, cpu = time.monotonic(), cpu_seconds()
    time.sleep(3)
    share = (cpu_seconds() - cpu) / (time.monotonic() - start)
    print(f"Hidden window used {share:.1%} of one CPU core", flush=True)
    assert share < 0.25, "Hidden window appears to be continuously polling"


def check(exe, choice):
    api = c.WinDLL("user32", use_last_error=True)
    api.GetWindowThreadProcessId.argtypes = [w.HWND, c.POINTER(w.DWORD)]
    api.GetWindowTextW.argtypes = [w.HWND, w.LPWSTR, c.c_int]
    api.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
    api.IsWindowVisible.argtypes = [w.HWND]
    callback = c.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)

    with tempfile.TemporaryDirectory(prefix="oa-window-") as cfg:
        pref = Path(cfg) / "window-v1.json"
        if choice != "ask":
            pref.write_text(json.dumps({"close": choice}), encoding="utf-8")
        cmd = [exe, "--config-dir", cfg]
        proc = subprocess.Popen(cmd, creationflags=subprocess.CREATE_NO_WINDOW)
        try:
            def visible_window():
                assert proc.poll() is None, "Early exit"
                found = []

                @callback
                def visit(hwnd, _):
                    owner = w.DWORD()
                    api.GetWindowThreadProcessId(hwnd, c.byref(owner))
                    if owner.value == proc.pid and api.IsWindowVisible(hwnd):
                        title = c.create_unicode_buffer(128)
                        api.GetWindowTextW(hwnd, title, len(title))
                        if title.value == "Omni Arrow":
                            found.append(hwnd)
                    return True

                api.EnumWindows(visit, 0)
                return found[0] if len(found) == 1 else None

            window = wait(visible_window, "Native window did not open")
            time.sleep(0.7)
            assert visible_window() == window
            assert api.PostMessageW(window, 0x0010, 0, 0)  # WM_CLOSE, only our test PID
            if choice == "quit":
                assert proc.wait(timeout=8) == 0
            elif choice == "background":
                wait(lambda: proc.poll() is None and not api.IsWindowVisible(window),
                     "Expected the window to hide without quitting")
                check_background_idle(proc)
                subprocess.run(cmd, timeout=7, check=True, creationflags=subprocess.CREATE_NO_WINDOW)
                assert wait(visible_window, "Reopening failed") == window
                time.sleep(0.6)
                assert visible_window() == window
            else:
                time.sleep(1)
                assert visible_window() == window and not pref.exists()
            print("Windows WM_CLOSE", choice, "OK", flush=True)
        finally:
            # Only ever terminate our isolated, idle test process.
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=8)


if __name__ == "__main__":
    binary = Path(sys.argv[1]).resolve(strict=True)
    try:
        for behavior in ("ask", "background", "quit"):
            check(binary, behavior)
    finally:
        test_failed = sys.exc_info()[0] is not None
        from finish_test import ROOT, audit
        if (ROOT / "dist" / "SHA256SUMS.txt").is_file():
            # Never assume the build under test is accepted. This step is read-only.
            try:
                hashes, versions, _, review = audit(ROOT, {})
                print("Release audit", len(hashes), "checked", versions, "review", len(review))
            except Exception as error:
                print("Release audit failed. Files preserved.", error, file=sys.stderr)
                if not test_failed:
                    raise
