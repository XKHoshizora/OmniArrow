"""Run the read-only X11 session probe against a private bus and Xvfb.

Pass the Rust test command (including a QEMU prefix if needed), or let Cargo
locate the native test executable. No real session, desktop or input needed.
"""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib


PROBE = "preview::platform::session::tests::desktop_status_only"


def test_command():
    if sys.argv[1:]:
        return sys.argv[1:]
    output = subprocess.check_output([
        "cargo", "test", "--locked", "--no-run", "--message-format=json-render-diagnostics",
    ])
    exe, = (item["executable"] for item in map(json.loads, output.splitlines())
            if item.get("executable") and item["profile"]["test"])
    return [exe]


class Session(dbus.service.Object):
    overrides = {}
    reads = 0

    @dbus.service.method("org.freedesktop.DBus.Properties", in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        assert interface == "org.freedesktop.login1.Session"
        self.reads += 1
        return {
            "User": dbus.Struct((dbus.UInt32(os.getuid()), dbus.ObjectPath("/user")), signature="uo"),
            "Id": "test", "Active": True, "Remote": False, "LockedHint": False,
            "State": "active", "Class": "user", "Type": "x11",
            "Display": "", "VTNr": dbus.UInt32(2), **self.overrides,
        }


class Locker(dbus.service.Object):
    active = False
    reads = 0

    @dbus.service.method("org.gnome.ScreenSaver", in_signature="", out_signature="b")
    def GetActive(self):
        self.reads += 1
        return self.active


def exercise(cmd, env, session, locker):
    # Only the desktop service path exists. This reproduces a user-service
    # launcher with no process login session and no logind Display property.
    for name, changes, active, allowed in [
        ("launcher without session id", {}, False, True),
        ("direct launch", {}, False, True),
        ("other login session", {"Id": "different"}, False, False),
        ("locked by logind", {"LockedHint": True}, False, False),
        ("locked by GNOME", {}, True, False),
        ("other terminal", {"VTNr": dbus.UInt32(3)}, False, False),
        ("remote session", {"Remote": True}, False, False),
        ("malformed lock state", {"LockedHint": "no"}, False, False),
        ("resumed", {}, False, True),
    ]:
        session.overrides, locker.active = changes, active
        session.reads = locker.reads = 0
        probe_env = dict(env, OA_TEST_EXPECT_UNLOCKED=str(int(allowed)))
        if name == "launcher without session id":
            probe_env.pop("XDG_SESSION_ID", None)
        result = subprocess.run([
            "xvfb-run", "-a", "-s", "-screen 0 800x600x24 -nolisten tcp -noreset",
            "sh", "-ec", 'xprop -root -f XFree86_VT 32i -set XFree86_VT 2\nxset s off\nexec "$@"',
            "fixture", *cmd, "--ignored", "--exact", PROBE, "--test-threads=1",
        ], env=probe_env, timeout=40,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        if result.returncode or b"1 passed" not in result.stdout or not session.reads:
            raise RuntimeError(f"{name} failed: {result.stdout.decode(errors='replace')}")
        if (allowed or active) and not locker.reads:
            raise RuntimeError(f"{name} missed the desktop lock check")
        print("Session check passed", name, flush=True)


def main():
    cmd = test_command()
    dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
    with tempfile.TemporaryDirectory(prefix="oa-session-") as tmp:
        env = dict(os.environ, HOME=tmp, XDG_RUNTIME_DIR=tmp, XDG_CURRENT_DESKTOP="ubuntu:GNOME",
                   XDG_SESSION_TYPE="x11", XDG_SESSION_ID="test")
        for key in ("DISPLAY", "XAUTHORITY", "WAYLAND_DISPLAY"):
            env.pop(key, None)
        address = "unix:path=" + str(Path(tmp) / "bus")
        env["DBUS_SYSTEM_BUS_ADDRESS"] = env["DBUS_SESSION_BUS_ADDRESS"] = address
        daemon = subprocess.Popen([
            "dbus-daemon", "--session", "--nofork", "--address=" + address, "--print-address=1",
        ], stdout=subprocess.PIPE, env=env)
        try:
            if not daemon.stdout.readline().startswith(address.encode()):
                raise RuntimeError("Could not create an isolated D-Bus daemon")
            bus = dbus.bus.BusConnection(address)
            login = dbus.service.BusName("org.freedesktop.login1", bus)
            saver = dbus.service.BusName("org.gnome.ScreenSaver", bus)
            session = Session(login, "/org/freedesktop/login1/session/auto")
            locker = Locker(saver, "/org/gnome/ScreenSaver")
            loop = GLib.MainLoop()
            with ThreadPoolExecutor(max_workers=1) as pool:
                work = pool.submit(exercise, cmd, env, session, locker)
                work.add_done_callback(lambda _: GLib.idle_add(loop.quit))
                loop.run()
                work.result()
        finally:
            if daemon.poll() is None:
                daemon.terminate()
            daemon.wait(timeout=5)
            daemon.stdout.close()


if __name__ == "__main__":
    main()
