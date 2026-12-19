"""Exercise a built binary with throwaway settings. Never starts LAN sharing."""
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
import sys
import tempfile
from urllib.parse import urlsplit
from urllib.request import ProxyHandler, Request, build_opener


def check(command, directory, expected, new):
    p = subprocess.Popen(
        [*command, "--no-open", "--config-dir", directory],
        stdout=subprocess.PIPE,
        creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0),
    )
    try:
        def startup():
            assert p.stdout.readline().startswith(b"Omni Arrow ")
            return urlsplit(p.stdout.readline().decode().strip())

        with ThreadPoolExecutor(1) as reader:
            try:
                parts = reader.submit(startup).result(timeout=12)
            except Exception:
                p.kill()
                raise
        assert parts.hostname == "127.0.0.1" and len(parts.fragment) == 64
        origin = f"http://{parts.netloc}"
        http = build_opener(ProxyHandler({}))
        with http.open(origin, timeout=4) as page:
            assert b"Omni Arrow" in page.read()

        def api(cmd=None):
            path = "/api/action" if cmd else "/api/state"
            body = json.dumps(cmd).encode() if cmd else None
            req = Request(origin + path, data=body, headers={
                "Authorization": "Bearer " + parts.fragment,
                "Origin": origin,
                "Content-Type": "application/json",
            })
            with http.open(req, timeout=6) as res:
                return json.load(res)

        s = api()
        assert s["mode"] == expected and s["role"] == "idle"
        previous, choice = {"smart": ("system", "en"), "click": ("en", "ja"),
                            "always": ("ja", "zh")}[expected]
        assert s["language"] == previous and s["locale"] in ("zh", "en", "ja")
        changed = api({"action": "language", "language": choice})
        assert changed["locale"] == choice == changed["language"]
        assert changed["role"] == "idle" and not changed["devices"]
        assert s["devices"] == [] and not s["ready"] and not s["focus"]["split"]
        assert s["focus"]["mouse"] == s["focus"]["keyboard"] == "local"
        assert s["local"]["w"] > 0 and s["local"]["h"] > 0 and not s["problem"]
        assert api({"action": "mode", "mode": new})["mode"] == new
        api({"action": "quit"})
        assert p.wait(timeout=8) == 0
        print(s["local"]["os"], "idle", expected, "->", new, "OK")
    finally:
        if p.poll() is None:
            p.kill()
        p.wait()
        p.stdout.close()


if __name__ == "__main__":
    executable = Path(sys.argv[1]).resolve(strict=True)
    command = [*sys.argv[2:], executable]
    version = subprocess.check_output([*command, "--version"], timeout=10).decode().strip()
    assert version.startswith("Omni Arrow ")
    print(version)
    with tempfile.TemporaryDirectory() as cfg:
        for old, new in [("smart", "click"), ("click", "always"), ("always", "smart")]:
            check(command, cfg, old, new)
