"""Exercise two Rust test executables on loopback with synthetic input and images."""
import argparse
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time


CASE = "preview::tests::lan::two_computer_latency"
ARGS = ["--exact", CASE, "--ignored", "--nocapture", "--test-threads=1"]


def run(source, receiver):
    for cmd in (source, receiver):
        tests = subprocess.check_output([*cmd, "--list", "--ignored"], timeout=15)
        if f"{CASE}: test".encode() not in tests.splitlines():
            raise ValueError(f"Missing interop fixture in {cmd[-1]}")
    env = dict(os.environ, OA_FIXTURE_SOURCE="127.0.0.1", OA_FIXTURE_RECEIVER="127.0.0.1")
    with tempfile.TemporaryDirectory(prefix="oa-interop-") as tmp:
        log = Path(tmp) / "receiver.log"
        with log.open("xb") as out:
            child = subprocess.Popen(
                [*receiver, *ARGS], env=dict(env, OA_FIXTURE_ROLE="receiver"),
                stdout=out, stderr=subprocess.STDOUT,
            )
            try:
                deadline = time.monotonic() + 20
                while not (match := re.search(rb"OA_FIXTURE_READY (\d+)", log.read_bytes())):
                    if child.poll() is not None or time.monotonic() >= deadline:
                        raise RuntimeError("Loopback fixture did not start")
                    time.sleep(0.05)
                result = subprocess.run(
                    [*source, *ARGS], check=True, timeout=120,
                    env=dict(env, OA_FIXTURE_ROLE="source", OA_FIXTURE_PORT=match[1].decode()),
                    stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                )
                lines = result.stdout.decode(errors="replace").splitlines()
                for line in lines:
                    if "OA_RTT " in line:
                        print("OA_RTT " + line.split("OA_RTT ", 1)[1], flush=True)
                if child.wait(timeout=12) or not all(
                    b"OA_FIXTURE_DONE entries=400 " in data for data in [result.stdout, log.read_bytes()]
                ):
                    raise RuntimeError("Incomplete interop run")
                print("Both test endpoints completed 400 round trips")
            finally:
                if child.poll() is None:
                    child.kill()
                    child.wait(timeout=8)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("receiver", type=Path)
    for end in ("source", "receiver"):
        parser.add_argument(f"--{end}-qemu", help="QEMU executable for this test binary")
        parser.add_argument(f"--{end}-sysroot", type=Path)
        parser.add_argument(f"--{end}-cpu", help="CPU model for QEMU")
    options = parser.parse_args()

    def command(end):
        exe = getattr(options, end).resolve(strict=True)
        emulator = getattr(options, end + "_qemu")
        sysroot = getattr(options, end + "_sysroot")
        cpu = getattr(options, end + "_cpu")
        if not any((emulator, sysroot, cpu)):
            return [exe]
        if not all((emulator, sysroot, cpu)):
            parser.error(f"For {end}, specify qemu, sysroot and cpu together")
        return [emulator, "-cpu", cpu, "-L", sysroot, exe]

    run(command("source"), command("receiver"))
