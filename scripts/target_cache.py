"""Run local builds and tests with isolated scratch space and bounded Cargo intermediates."""
import argparse
import contextlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

from build_cache import BuildCache, Busy, plain
from finish_test import end_of_run

ROOT = Path(__file__).resolve().parents[1]


def local_cache(root):
    return BuildCache(plain(root / "target" / ".omniarrow-cache"), local=True)


def sweep(root, *, apply):
    """Also run on the Windows side of the WSL launcher, never inside a live build."""
    cache = local_cache(root)
    if not cache.root.exists():
        return
    try:
        with cache.session():
            report = cache.prune(apply=apply)
    except Busy:
        print("target cache: active, skipped", flush=True)
        return
    print("target cache:", json.dumps(report, sort_keys=True), flush=True)


def finish(root):
    try:
        sweep(root, apply=True)
    finally:
        end_of_run(root)


@contextlib.contextmanager
def child_lock(fd):
    if os.name != "nt":
        yield {"pass_fds": (fd,)}
        return
    import msvcrt
    handle = msvcrt.get_osfhandle(fd)
    startup = subprocess.STARTUPINFO()
    startup.lpAttributeList = {"handle_list": [handle]}
    os.set_handle_inheritable(handle, True)
    try:
        yield {"startupinfo": startup, "close_fds": True}
    finally:
        os.set_handle_inheritable(handle, False)


def run(root, command):
    # Do not change CARGO_TARGET_DIR. Completed programs and packaging
    # inputs stay at their usual location, outside the eviction boundary.
    # A launcher such as xvfb-run can exit just before its last child closes
    # the inherited lock. Wait briefly for a real release. Never steal it or
    # retry the command itself. Inspection and pruning remain nonblocking.
    with local_cache(root).session(wait_seconds=2) as cache:
        cache.prune(apply=True)
        try:
            with cache.work() as work:
                linux_package = any(Path(arg).name == "build-linux.sh" for arg in command[:2])
                kind = "release" if "--release" in command or linux_package else "debug"
                # A Python or browser check must not renew a cold Rust cache.
                cargo = Path(command[0]).stem.lower() == "cargo" or linux_package
                build = cache.slot(kind, touch=cargo) / "cargo"
                env = dict(os.environ, CARGO_BUILD_BUILD_DIR=str(build),
                           PYTHONDONTWRITEBYTECODE="1", OA_TEST_TEMP=str(work),
                           TMPDIR=str(work), TMP=str(work), TEMP=str(work))
                executable = shutil.which(command[0]) or command[0]
                with child_lock(cache.lock_fd) as options:
                    child = subprocess.Popen([executable, *command[1:]], env=env, **options)
                try:
                    return child.wait()
                finally:
                    if child.poll() is None:
                        child.terminate()
                        try:
                            child.wait(timeout=15)
                        except subprocess.TimeoutExpired:
                            child.kill()
                            child.wait()
        finally:
            try:
                report = cache.prune(apply=True)
                print("target cache:", json.dumps(report, sort_keys=True), file=sys.stderr, flush=True)
            finally:
                end_of_run(root)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    actions.add_parser("status")
    actions.add_parser("prune").add_argument("--apply", action="store_true")
    actions.add_parser("run").add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    if args.action == "run":
        if not args.command:
            parser.error("expected a build or test command")
        return run(ROOT, args.command)
    sweep(ROOT, apply=args.action == "prune" and args.apply)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, RuntimeError) as exc:
        sys.exit(f"Local build stopped: {exc}")
