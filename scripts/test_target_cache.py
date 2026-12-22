"""Exercise only isolated build trees. No machine configuration or real releases."""
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest.mock import patch

from build_cache import Busy, MAX_AGE, OWNER, usage
from target_cache import child_lock, local_cache, run, sweep


class TargetCleanup(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name).resolve()
        self.cache = local_cache(self.root)

    def test_fixture_export_requires_current_plain_scratch_marker(self):
        import build_wsl
        with patch.object(build_wsl, "ROOT", self.root), self.cache.session(), self.cache.work() as work:
            self.assertEqual(build_wsl.fixture_dir(work.name), work)
            for name in ("", "../" + work.name, "dev", "run-missing0"):
                with self.assertRaises(ValueError):
                    build_wsl.fixture_dir(name)
            marker = work / OWNER
            try:
                marker.write_text("run-invalid0")
                with self.assertRaises(ValueError):
                    build_wsl.fixture_dir(work.name)
            finally:
                marker.write_text(work.name)

    def test_success_failure_missing_command_and_no_final_output_eviction(self):
        keep = [self.root / name for name in (
            "target/qa-090/acceptance-hashes.json", "target/release/omniarrow",
            "target/live-test/guide.py", "dist/SHA256SUMS.txt", "target/qa-901/test.exe")]
        for file in keep:
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(b"keep")
        script = """
import os, pathlib, tempfile, sys
p = pathlib.Path(os.environ["OA_TEST_TEMP"])
assert pathlib.Path(tempfile.gettempdir()).samefile(p)
assert os.environ["PYTHONDONTWRITEBYTECODE"] == "1"
(p / "scratch").write_bytes(b"discard")
c = pathlib.Path(os.environ["CARGO_BUILD_BUILD_DIR"])
c.mkdir(parents=True, exist_ok=True)
(c / "intermediate").write_bytes(b"reuse")
sys.exit(int(sys.argv[1]))
"""
        for code in (0, 9):
            self.assertEqual(run(self.root, [sys.executable, "-c", script, str(code)]), code)
            self.assertEqual(list(self.cache.root.glob("run-*")), [])
        with self.assertRaises(FileNotFoundError):
            run(self.root, [str(self.root / "missing-command")])
        self.assertEqual(list(self.cache.root.glob("run-*")), [])
        with self.cache.session():
            self.assertTrue((self.cache.root / "debug/cargo/intermediate").exists())
            self.cache.prune(limit=0, apply=True)
            self.assertFalse((self.cache.root / "debug").exists())
        self.assertTrue(all(f.read_bytes() == b"keep" for f in keep))

    def test_expiry_and_interruption_do_not_adopt_old_or_unmarked_files(self):
        sweep(self.root, apply=False)
        self.assertFalse(self.cache.root.exists())
        with self.cache.session():
            now = time.time()
            for name in ("debug", "release"):
                slot = self.cache.slot(name)
                (slot / "cargo").mkdir()
                (slot / "cargo/cache").write_bytes(b"x" * 512)
            old = self.cache.root / "debug"
            os.utime(old / OWNER, (now - MAX_AGE - 1,) * 2)
            interrupted = self.cache.root / "run-abcd1234"
            interrupted.mkdir()
            (interrupted / OWNER).write_text(interrupted.name)
            (interrupted / "partial").touch()
            for name in ("run-00000000", "untouched"):
                (self.cache.root / name).mkdir()
            plan = self.cache.prune()
            self.assertEqual([i["reason"] for i in plan["plan"]], ["abandoned", "expired"])
            self.assertTrue(interrupted.exists() and old.exists())
        sweep(self.root, apply=True)
        self.assertFalse(interrupted.exists() or old.exists())
        self.assertTrue(all((self.cache.root / n).exists()
                            for n in ("untouched", "run-00000000", "release")))

    def test_active_child_keeps_cache_locked_when_launcher_goes_away(self):
        with self.cache.session():
            with child_lock(self.cache.lock_fd) as options:
                process = subprocess.Popen([sys.executable, "-c", "input()"],
                                           stdin=subprocess.PIPE, **options)
        try:
            with self.assertRaises(Busy), local_cache(self.root).session():
                self.fail("child still owns the lock")
            sweep(self.root, apply=True)
        finally:
            process.communicate(b"done\n", timeout=12)
        with self.cache.session():
            self.assertEqual(self.cache.prune()["plan"], [])

    def test_successive_commands_wait_for_inherited_lock_but_never_steal_it(self):
        with self.cache.session():
            with child_lock(self.cache.lock_fd) as options:
                child = subprocess.Popen([sys.executable, "-c", "import sys; sys.stdin.read()"],
                                         stdin=subprocess.PIPE, **options)
        try:
            with self.assertRaises(Busy), self.cache.session(wait_seconds=0.06):
                self.fail("live child must retain its lock")
            done = threading.Timer(0.12, child.stdin.close)
            done.start()
            try:
                self.assertEqual(run(self.root, [sys.executable, "-c", "pass"]), 0)
            finally:
                done.join()
        finally:
            child.stdin.close()
            self.assertEqual(child.wait(timeout=12), 0)
        self.assertFalse(list(self.cache.root.glob("run-*")))

    def test_python_check_does_not_renew_cold_compiler_outputs(self):
        with self.cache.session():
            marker = self.cache.slot("debug") / OWNER
            os.utime(marker, (time.time() - 600,) * 2)
            last = marker.stat().st_mtime_ns
        self.assertEqual(run(self.root, [sys.executable, "-c", "pass"]), 0)
        self.assertEqual(marker.stat().st_mtime_ns, last)

    @unittest.skipUnless(shutil.which("cargo") and shutil.which("rustc"), "needs a Rust toolchain")
    def test_real_cargo_keeps_the_program_after_intermediate_eviction(self):
        # No dependency resolution, project sources or desktop adapter.
        manifest = self.root / "Cargo.toml"
        manifest.write_text('[package]\nname = "oa-cache-sample"\nversion = "1.0.0"\nedition = "2024"\n')
        (self.root / "src").mkdir()
        (self.root / "src/lib.rs").write_text("pub fn sample() {}")
        (self.root / "src/main.rs").write_text("fn main() { oa_cache_sample::sample() }")
        target = self.root / "target"
        with patch.dict(os.environ, CARGO_TARGET_DIR=str(target)):
            code = run(self.root, ["cargo", "build", "--offline", "--release", "--bin", "oa-cache-sample",
                                   "--manifest-path", str(manifest)])
        self.assertEqual(code, 0)
        compiled = self.cache.root / "release/cargo"
        # Fingerprint directory names vary by Cargo version. Look for the
        # actual intermediate library produced for the requested binary.
        self.assertTrue(any(compiled.rglob("*.rlib")))
        binary = target / "release" / ("oa-cache-sample.exe" if os.name == "nt" else "oa-cache-sample")
        self.assertTrue(binary.is_file())
        with self.cache.session():
            self.cache.prune(limit=0, apply=True)
        self.assertFalse(compiled.exists())
        self.assertTrue(binary.is_file())
        self.assertFalse(list(target.rglob("*.rlib")))

    @unittest.skipIf(os.name == "nt", "Windows reparse points are always preserved")
    def test_unix_scratch_can_contain_ephemeral_links_and_sockets(self):
        import socket
        keep = self.root / "source"
        keep.mkdir()
        (keep / "file").touch()
        with self.cache.session():
            with self.cache.work() as work:
                (work / "ref").symlink_to(keep)
                os.mkfifo(work / "pipe")
                # Unix socket paths have a small platform-specific length limit.
                if len(os.fsencode(work / "s")) < 100:
                    with socket.socket(socket.AF_UNIX) as sock:
                        sock.bind(str(work / "s"))
            self.assertFalse(work.exists())
            self.assertTrue((keep / "file").is_file())

    def test_quota_oldest_first_and_unknown_files_preserved(self):
        with self.cache.session():
            old = self.cache.slot("debug")
            young = self.cache.slot("release")
            os.utime(old / OWNER, (time.time() - 60,) * 2)
            (old / "cargo").mkdir()
            (old / "cargo/build").write_bytes(b"test")
            self.assertEqual(self.cache.prune(limit=usage(young))["plan"][0]["slot"], "debug")
            (old / "file-from-user").touch()
            self.assertEqual(self.cache.prune(limit=0, apply=True)["preserved"], ["debug"])
            self.assertTrue((old / "file-from-user").exists())

    def test_failed_clean_preserves_tag_for_retry(self):
        with self.cache.session():
            path = self.cache.slot("debug")
            (path / "cargo").mkdir()
            with patch("build_cache.shutil.rmtree", side_effect=PermissionError), self.assertRaises(PermissionError):
                self.cache.prune(limit=0, apply=True)
            self.assertTrue((path / OWNER).is_file())
            self.cache.prune(limit=0, apply=True)
            self.assertFalse(path.exists())

    @unittest.skipUnless(os.name == "nt", "Windows read-only disposition")
    def test_owned_readonly_files_are_removed_on_success_error_and_interrupt(self):
        with self.cache.session():
            for error in (None, RuntimeError, KeyboardInterrupt):
                try:
                    with self.cache.work() as work:
                        for leaf in (work / "top", work / "repo/.git/objects/ab/leaf"):
                            leaf.parent.mkdir(exist_ok=True, parents=True)
                            leaf.write_bytes(b"fixture")
                            leaf.chmod(stat.S_IREAD)
                        if error:
                            raise error()
                except (RuntimeError, KeyboardInterrupt) as exc:
                    self.assertIs(type(exc), error)
                self.assertFalse(work.exists())
            self.assertEqual(self.cache.prune()["plan"], [])

    @unittest.skipUnless(os.name == "nt", "Windows read-only disposition")
    def test_readonly_alias_busy_and_unowned_files_are_never_modified(self):
        import _winapi

        original = self.root / "keep"
        original.write_bytes(b"keep")
        with self.cache.session():
            work = self.cache.root / "run-busy0000"
            work.mkdir()
            owner = work / OWNER
            file = work / "leaf"
            file.hardlink_to(original)
            original.chmod(stat.S_IREAD)
            try:
                for tagged in (False, True):
                    if tagged:
                        owner.write_text(work.name)
                    self.assertEqual(self.cache.prune(apply=True)["preserved"], [work.name])
                    self.assertTrue(original.samefile(file))
                    self.assertTrue(original.stat().st_file_attributes & stat.FILE_ATTRIBUTE_READONLY)
            finally:
                original.chmod(stat.S_IWRITE)
            file.unlink()
            file.write_bytes(b"temporary")
            file.chmod(stat.S_IREAD)
            handle = _winapi.CreateFile(str(file), 0x80000000, 1, 0, 3, 0, 0)
            try:
                report = self.cache.prune(apply=True)
                self.assertEqual(report["preserved"], [work.name])
                self.assertEqual(report["plan"], [])
                self.assertEqual(report["after"], report["before"])
                self.assertEqual(owner.read_text(), work.name)
                self.assertTrue(file.stat().st_file_attributes & stat.FILE_ATTRIBUTE_READONLY)
                with self.cache.work() as other:
                    self.assertNotEqual(other, work)
            finally:
                _winapi.CloseHandle(handle)
            self.assertEqual(self.cache.prune()["plan"][0]["slot"], work.name)
            self.cache.prune(apply=True)
            self.assertFalse(work.exists())
            self.assertEqual(original.read_bytes(), b"keep")

    def test_preserve_symlink_targets_and_reject_redirected_root(self):
        outside = self.root / "user"
        outside.mkdir()
        (outside / "keep").touch()
        with self.cache.session():
            slot = self.cache.slot("debug")
            (slot / "cargo").mkdir()
            def redirect(link, dest):
                if os.name == "nt":
                    # Junctions exercise the Windows directory reparse check
                    # without requiring permission to create symbolic links.
                    import _winapi
                    _winapi.CreateJunction(str(dest), str(link))
                else:
                    link.symlink_to(dest, target_is_directory=True)
            redirect(slot / "cargo/link", outside)
            self.assertEqual(self.cache.prune(limit=0, apply=True)["preserved"], ["debug"])
            self.assertTrue((outside / "keep").exists())
        redirect(outside / "target", self.root / "target")
        with self.assertRaises(ValueError):
            local_cache(outside)


if __name__ == "__main__":
    unittest.main()
