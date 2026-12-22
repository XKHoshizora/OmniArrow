"""Build Omni Arrow on Windows using its dedicated, size-limited WSL disk."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from build_cache import BuildCache, GIB, LIMIT, OWNER, RUN, plain
from target_cache import finish, sweep

DISTRO = "OmniArrow-Build"
USER = "oa-build"
BASE = Path("/mnt/e/OmniArrow-Build")
INSTALL = Path("/home/oa-build/.local/share/omniarrow")
SDK = INSTALL / "sdk"
CACHE = Path("/home/oa-build/.cache/omniarrow")
PACKAGES = ("windows", "amd64", "arm64", "armhf")
FIXTURES = ("test-windows", "test-arm64", "web-assets")
CHECKS = ("status", "prune", "test", "fmt", *FIXTURES)
MAX_DISK = 32 * GIB
MIN_E = 24 * GIB
MIN_C = 8 * GIB


def require_space(path, minimum):
    available = shutil.disk_usage(path).free
    if available < minimum:
        raise RuntimeError(f"Low space on {path}: {available/GIB:.1f} GiB free, "
                           f"{minimum/GIB:.1f} GiB required")


def launch(args):
    import winreg
    location = plain(Path(r"E:\OmniArrow-Build\Ubuntu"))
    plain(location / "ext4.vhdx").stat()
    key = r"Software\Microsoft\Windows\CurrentVersion\Lxss"
    with winreg.OpenKey(winreg.HKEY_CURRENT_USER, key) as root:
        for i in range(winreg.QueryInfoKey(root)[0]):
            guid = winreg.EnumKey(root, i)
            with winreg.OpenKey(root, guid) as child:
                if winreg.QueryValueEx(child, "DistributionName")[0] != DISTRO:
                    continue
                path = Path(winreg.QueryValueEx(child, "BasePath")[0])
                if plain(path) != location or winreg.QueryValueEx(child, "Version")[0] != 2:
                    raise RuntimeError("Unexpected build distribution. Check the disk on E: first.")
                break
        else:
            raise RuntimeError(f"{DISTRO} is not registered. See CONTRIBUTING.md.")
    if args.action not in ("status", "prune"):
        require_space(location, MIN_E)
        require_space("C:/", MIN_C)
    exe = Path(os.environ["SystemRoot"]) / "System32" / "wsl.exe"
    cmd = [str(exe), "--distribution", DISTRO, "--user", USER, "--cd", str(ROOT),
           "--exec", "/usr/bin/python3", "-I", "-B", "scripts/build_wsl.py"]
    if args.action in FIXTURES:
        folder = plain(Path(os.environ.get("OA_TEST_TEMP", "")))
        if folder != fixture_dir(folder.name):
            raise ValueError("Use target_cache.py run to own the fixture directory")
        cmd += ["--test-run", folder.name]
    temp = plain(location.parent / "work")
    temp.mkdir(exist_ok=True)
    host = dict(os.environ, TEMP=str(temp), TMP=str(temp))
    building = args.action not in ("status", "prune")
    sweep(ROOT, apply=building or args.apply)
    try:
        return subprocess.call(cmd + sys.argv[1:] + ["--distro-id", guid], env=host)
    finally:
        if building:
            finish(ROOT)


def verify_guest(guid):
    import pwd
    if (not guid or os.environ.get("WSL_DISTRO_NAME") != DISTRO or
            pwd.getpwuid(os.getuid()).pw_name != USER or
            Path("/etc/omniarrow-build-id").read_text().strip() != guid):
        raise RuntimeError("Run via the Windows launcher. Refusing to use a personal WSL disk.")
    if not ROOT.is_relative_to("/mnt/e") or not plain(SDK).is_dir():
        raise RuntimeError("Expected the checkout on E: and a provisioned build SDK.")
    if shutil.disk_usage("/").total > MAX_DISK:
        raise RuntimeError("The build filesystem exceeds the 32 GiB limit.")
    for path in (SDK, INSTALL / "node"):
        if plain(path).stat().st_dev != Path("/").stat().st_dev:
            raise RuntimeError(f"Unexpected filesystem for {path}")
    plain(CACHE).mkdir(mode=0o700, parents=True, exist_ok=True)
    if CACHE.stat().st_dev != Path("/").stat().st_dev or CACHE.is_mount():
        raise RuntimeError("The build cache must be on the dedicated Linux filesystem.")


def guard(guest_free):
    require_space("/mnt/e", MIN_E)
    require_space("/mnt/c", MIN_C)
    require_space("/", guest_free)


def run(cache, work, env, *cmd, stdout=None):
    print("+", *cmd, flush=True)
    guard(4 * GIB)
    process = subprocess.Popen(cmd, env=env, cwd=work, start_new_session=True, stdout=stdout,
                               pass_fds=(cache.lock_fd,))
    try:
        while True:
            try:
                result = process.wait(timeout=5)
                break
            except subprocess.TimeoutExpired:
                guard(4 * GIB)
        if result:
            raise subprocess.CalledProcessError(result, cmd)
    finally:
        if process.poll() is None:
            os.killpg(process.pid, signal.SIGTERM)
            try:
                process.wait(timeout=15)
            except subprocess.TimeoutExpired:
                os.killpg(process.pid, signal.SIGKILL)
                process.wait()


def snapshot(work):
    # The tracked working tree includes edits but excludes profiles, personal
    # files, existing binaries, node_modules and the published distribution.
    paths = subprocess.check_output(["/usr/bin/git", "ls-files", "-z"], cwd=ROOT)
    for entry in paths.split(b"\0"):
        if not entry:
            continue
        name = Path(os.fsdecode(entry))
        if name.is_absolute() or ".." in name.parts or name.parts[0] in (".git", "target", "dist"):
            raise ValueError("Unexpected input path")
        source = plain(ROOT / name)
        if not source.is_file():
            raise RuntimeError(f"Missing tracked file: {name}")
        dest = work / name
        dest.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, dest)


def environment(cache, work, offline):
    zig = cache.slot("zig")
    nsis = SDK / "nsis"
    paths = [SDK / "cargo/bin", SDK / "mingw/usr/bin", nsis / "bin", SDK / "tools/ziglang",
             SDK / "zig-cross/bin", INSTALL / "node/bin", "/usr/bin", "/bin"]
    env = dict(PATH=":".join(map(str, paths)), LANG="C.UTF-8", PYTHONDONTWRITEBYTECODE="1",
               CARGO_HOME=str(SDK / "cargo"), RUSTUP_HOME=str(SDK / "rustup"),
               CARGO_INCREMENTAL="0", CARGO_BUILD_JOBS="5", RAYON_NUM_THREADS="5",
               CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0",
               CARGO_NET_OFFLINE=str(offline).lower(), CARGO_TERM_COLOR="never",
               npm_config_update_notifier="false",
               npm_config_cache=str(cache.slot("web") / "npm"), NSISDIR=str(nsis / "share/nsis"),
               ZIG_GLOBAL_CACHE_DIR=str(zig / "global"), ZIG_LOCAL_CACHE_DIR=str(zig / "local"),
               XDG_CACHE_HOME=str(zig / "xdg"), OA_CROSS_ROOT=str(SDK / "arm-libs/usr"),
               CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="x86_64-w64-mingw32-gcc",
               CC_x86_64_pc_windows_gnu="x86_64-w64-mingw32-gcc",
               CXX_x86_64_pc_windows_gnu="x86_64-w64-mingw32-g++",
               AR_x86_64_pc_windows_gnu="x86_64-w64-mingw32-ar", WINDRES="x86_64-w64-mingw32-windres")
    for name in ("HOME", "TMPDIR", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_RUNTIME_DIR"):
        path = work / name.lower()
        path.mkdir(mode=0o700)
        env[name] = str(path)
    return env


def export_packages(folder):
    output = plain(BASE / "artifacts")
    if not output.is_dir():
        raise RuntimeError("Missing build output folder")
    run_id = time.strftime("%Y%m%d-%H%M%S") + "-" + uuid.uuid4().hex[:10]
    final = output / run_id
    with tempfile.TemporaryDirectory(dir=output, prefix=".pending-") as stage:
        dest = plain(Path(stage) / "packages")
        dest.mkdir()
        copy_packages(folder, dest)
        if os.path.lexists(final):
            raise FileExistsError(final)
        dest.rename(final)
    print("Local packages:", final)


def copy_packages(folder, dest):
    hashes = {}
    for source in sorted(plain(folder).iterdir()):
        if not plain(source).is_file():
            raise ValueError("Unexpected package entry")
        with source.open("rb") as src, (dest / source.name).open("xb") as dst:
            shutil.copyfileobj(src, dst)
        with source.open("rb") as src, (dest / source.name).open("rb") as copy:
            h = hashlib.file_digest(src, "sha256").hexdigest()
            if hashlib.file_digest(copy, "sha256").hexdigest() != h:
                raise RuntimeError("Build copy did not match")
            hashes[source.name] = h
    if not hashes:
        raise ValueError("No local packages produced")
    with (dest / "SHA256SUMS.local.txt").open("x") as manifest:
        for name, h in hashes.items():
            print(f"{h}  {name}", file=manifest)


def fixture_dir(name):
    if not name or not RUN.fullmatch(name):
        raise ValueError("Invalid fixture run")
    dest = plain(ROOT / "target" / ".omniarrow-cache" / name)
    marker = plain(dest / OWNER)
    if (not dest.is_dir() or dest.is_mount() or not marker.is_file() or marker.stat().st_nlink != 1
            or marker.stat().st_size != len(name) or marker.read_bytes() != name.encode()):
        raise ValueError("Unowned fixture run")
    return dest


def web_assets(work, dest):
    """Stage only generated resources and license metadata for the native macOS build."""
    outputs = [work / "web" / name for name in ("dist", "dist-native")]
    files = [p for folder in outputs for p in plain(folder).rglob("*") if p.is_file()]
    files.extend(work / "web/node_modules" / package / name
                 for package in ("react", "react-dom", "scheduler", "lucide-react")
                 for name in ("LICENSE", "package.json"))
    for source in files:
        data = plain(source).read_bytes()
        target = plain(dest / source.relative_to(work))
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open("xb") as copy:
            copy.write(data)
        if target.read_bytes() != data:
            raise RuntimeError("Asset copy did not match")
    print("Staged web resources:", len(files))


def test_binary(args, cache, work, env):
    """Send a test harness only to the enclosing Windows scratch session."""
    windows = args.action == "test-windows"
    triple = "x86_64-pc-windows-gnu" if windows else "aarch64-unknown-linux-gnu"
    env["CARGO_TARGET_DIR"] = str(cache.slot("windows" if windows else "linux") / "cargo")
    run(cache, work, env, "cargo", "clippy", "--release", "--locked", "--target", triple,
        "--all-targets", "--", "-D", "warnings")
    mode = ["test", "--no-run", "--target", triple] if windows else [
        "zigbuild", "--tests", "--target", triple + ".2.28"]
    report = work / "tests.jsonl"
    with report.open("xb") as output:
        run(cache, work, env, "cargo", *mode, "--release", "--locked",
            "--message-format=json-render-diagnostics", stdout=output)
    with report.open() as entries:
        binary, = (plain(Path(item["executable"])) for item in map(json.loads, entries)
                   if item.get("executable") and item["profile"]["test"] and item["target"]["name"] == "omniarrow")
    if not binary.is_relative_to(env["CARGO_TARGET_DIR"]):
        raise ValueError("Unexpected test program")
    dest = fixture_dir(args.test_run) / ("checks.exe" if windows else "checks-arm64")
    with binary.open("rb") as src, dest.open("xb") as dst:
        shutil.copyfileobj(src, dst)
    with binary.open("rb") as src, dest.open("rb") as copy:
        digest = hashlib.file_digest(src, "sha256").hexdigest()
        if hashlib.file_digest(copy, "sha256").hexdigest() != digest:
            raise RuntimeError("Fixture copy did not match")
    print("Test only:", dest.name, digest)


def build(args, cache, work):
    guard(7 * GIB)
    snapshot(work)
    env = environment(cache, work, args.offline)

    def call(*cmd):
        run(cache, work, env, *cmd)

    if args.action == "fmt":
        # Format the snapshot only. Never overwrite a concurrent edit or
        # copy generated files, untracked sources or build outputs back.
        sources = {p: p.read_bytes() for p in [work / "build.rs", *(work / "src").rglob("*.rs")]}
        call("cargo", "fmt", "--all")
        for p, previous in sources.items():
            formatted = plain(p).read_bytes()
            if formatted == previous:
                continue
            dest = plain(ROOT / p.relative_to(work))
            if dest.stat().st_nlink != 1 or dest.read_bytes() != previous:
                raise RuntimeError(f"Source changed during formatting: {dest}")
            dest.write_bytes(formatted)
            print("Formatted", p.relative_to(work))
        return

    call("npm", "ci", "--prefix", "web", "--offline" if args.offline else "--prefer-offline",
         "--no-audit", "--no-fund")
    call("npm", "run", "build", "--prefix", "web")
    if args.action == "web-assets":
        web_assets(work, fixture_dir(args.test_run))
        return
    if args.action in FIXTURES:
        test_binary(args, cache, work, env)
        return
    if args.action == "test":
        env["CARGO_TARGET_DIR"] = str(cache.slot("dev") / "cargo")
        call("npm", "run", "check", "--prefix", "web")
        call("cargo", "fmt", "--all", "--", "--check")
        call("cargo", "clippy", "--locked", "--all-targets", "--features", "ui-preview", "--", "-D", "warnings")
        call("python3", "-B", "-m", "unittest", "discover", "-s", "scripts", "-p", "test_*.py")
        call("cargo", "test", "--locked", "--", "--test-threads=1")
        call("sh", "scripts/test-x11.sh")
        return
    for arch in PACKAGES if args.action == "all" else [args.action]:
        target = cache.slot("windows" if arch == "windows" else "linux") / "cargo"
        env["CARGO_TARGET_DIR"] = str(target)
        if arch == "windows":
            triple = "x86_64-pc-windows-gnu"
            call("cargo", "build", "--locked", "--release", "--target", triple)
            binary = target / triple / "release/omniarrow.exe"
            call("python3", "scripts/package.py", triple, str(binary))
            archive, = (work / "dist").glob("*-windows-x64.zip")
            call("python3", "scripts/package_windows.py", str(archive))
            if args.export:
                # Keep exactly the executable that was packaged and checked.
                with binary.open("rb") as src, (work / "dist/omniarrow.exe").open("xb") as dst:
                    shutil.copyfileobj(src, dst)
        else:
            call("sh", "scripts/build-linux.sh", arch)
    if args.export:
        if args.action == "all":
            with (work / "dist/THIRD-PARTY-NOTICES.txt").open("xb") as f:
                run(cache, work, env, "python3", "scripts/notices.py", stdout=f)
        guard(4 * GIB)
        require_space(BASE, MIN_E + sum(p.stat().st_size for p in (work / "dist").iterdir()))
        export_packages(work / "dist")


def inside(args):
    verify_guest(args.distro_id)
    os.umask(0o077)

    def interrupt(signum, frame):
        raise InterruptedError(f"Build interrupted by signal {signum}")

    signal.signal(signal.SIGTERM, interrupt)
    signal.signal(signal.SIGHUP, interrupt)
    with BuildCache(CACHE).session() as cache:
        def prune(apply):
            print(json.dumps(cache.prune(apply=apply), sort_keys=True), flush=True)

        print(f"{DISTRO} | free GiB: C {shutil.disk_usage('/mnt/c').free/GIB:.1f}, "
              f"E {shutil.disk_usage('/mnt/e').free/GIB:.1f}, guest {shutil.disk_usage('/').free/GIB:.1f} "
              f"| cache limit {LIMIT/GIB:.0f} GiB", flush=True)
        if args.action in ("status", "prune"):
            prune(args.apply)
            return
        prune(True)
        try:
            with cache.work() as work:
                build(args, cache, work)
        finally:
            prune(True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=(*CHECKS, *PACKAGES, "all"))
    parser.add_argument("--apply", action="store_true", help="Apply the prune preview")
    parser.add_argument("--offline", action="store_true", help="Use cached dependencies")
    output = parser.add_mutually_exclusive_group()
    output.add_argument("--export", action="store_true", help="Keep a verified copy in artifacts on E:")
    output.add_argument("--verify-only", dest="export", action="store_false",
                        help="Check the build without retaining packages (default)")
    parser.set_defaults(export=False)
    parser.add_argument("--distro-id", help=argparse.SUPPRESS)
    parser.add_argument("--test-run", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.apply and args.action != "prune":
        parser.error("--apply is only valid for prune")
    if args.export and args.action in CHECKS:
        parser.error("--export requires a package target or all")
    if os.name == "nt":
        if args.test_run:
            parser.error("--test-run is internal")
        return launch(args)
    inside(args)
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, RuntimeError, ValueError, subprocess.CalledProcessError) as exc:
        print(f"Build stopped: {exc}", file=sys.stderr)
        sys.exit(1)
