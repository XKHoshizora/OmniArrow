import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

import build_wsl
from build_cache import BuildCache, MAX_AGE, OWNER, usage


class BuildStorageTests(unittest.TestCase):
    def test_low_space_fails_before_spawning_a_build(self):
        with patch.object(build_wsl.shutil, "disk_usage") as disk:
            disk.return_value.free = build_wsl.MIN_E - 1
            with self.assertRaisesRegex(RuntimeError, "Low space"):
                build_wsl.require_space("E:/", build_wsl.MIN_E)
            disk.return_value.free = build_wsl.MIN_E
            build_wsl.require_space("E:/", build_wsl.MIN_E)

    def test_exports_are_isolated_and_verified(self):
        with tempfile.TemporaryDirectory() as folder:
            base = Path(folder).resolve()
            output = base / "artifacts"
            source = base / "packages"
            output.mkdir()
            source.mkdir()
            data = b"temporary package"
            (source / "payload.zip").write_bytes(data)
            with patch.object(build_wsl, "BASE", base):
                for _ in range(2):
                    build_wsl.export_packages(source)
                exports = set(output.iterdir())
                self.assertEqual(len(exports), 2)
                for path in exports:
                    self.assertEqual((path / "payload.zip").read_bytes(), data)
                    self.assertEqual((path / "SHA256SUMS.local.txt").read_text(),
                                     hashlib.sha256(data).hexdigest() + "  payload.zip\n")
                # A failed export must leave the existing packages intact.
                (source / "unexpected").mkdir()
                with self.assertRaises(ValueError):
                    build_wsl.export_packages(source)
                self.assertEqual(set(output.iterdir()), exports)
                for path in exports:
                    self.assertEqual((path / "payload.zip").read_bytes(), data)


@unittest.skipUnless(sys.platform == "linux", "Linux cache uses flock and fd-based removal")
class BuildCacheTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name).resolve()
        self.root = self.folder / "build"
        self.cache = BuildCache(self.root)

    def test_cleanup_on_success_exception_and_interrupt(self):
        with self.cache.session():
            for failure in (None, RuntimeError, KeyboardInterrupt):
                try:
                    with self.cache.work() as tmp:
                        (tmp / "partial").write_bytes(b"test")
                        if failure:
                            raise failure()
                except (RuntimeError, KeyboardInterrupt) as exc:
                    self.assertIs(type(exc), failure)
                self.assertFalse(tmp.exists())

    def test_oldest_first_and_preview(self):
        with self.cache.session():
            first = self.cache.slot("dev")
            newer = self.cache.slot("linux")
            (first / "cache").write_bytes(b"abc")
            now = time.time()
            os.utime(first / OWNER, (now - 10, now - 10))
            quota = usage(newer)
            pending = self.cache.prune(limit=quota)
            self.assertEqual([item["slot"] for item in pending["plan"]], ["dev"])
            self.assertTrue(first.exists())
            self.cache.prune(limit=quota, apply=True)
            self.assertFalse(first.exists())
            self.assertTrue(newer.exists())
            self.cache.prune(now=now + MAX_AGE + 10, apply=True)
            self.assertFalse(newer.exists())

    def test_refuse_unknown_and_links(self):
        outside = self.folder / "source"
        outside.mkdir()
        intact = outside / "Cargo.toml"
        intact.write_text("keep")
        with self.cache.session():
            (self.root / "windows").symlink_to(outside)
            (self.root / "unknown").mkdir()
            (self.root / "run-mine").mkdir()
            (self.root / "run-mine" / OWNER).write_text("run-mine")
            (self.root / "dev").mkdir()
            (self.root / "dev" / OWNER).write_text("web")
            (self.cache.slot("web") / "child").symlink_to(outside)
            plan = self.cache.prune(limit=0, apply=True)
            self.assertEqual(plan["preserved"], ["dev", "run-mine", "unknown", "windows"])
            self.assertEqual(intact.read_text(), "keep")
            with self.assertRaises(ValueError):
                self.cache.slot("windows")
            with self.assertRaises(ValueError):
                self.cache.slot("../source")

    def test_lock_and_hard_links(self):
        with self.assertRaises(RuntimeError):
            self.cache.prune(apply=True)
        with self.cache.session():
            slot = self.cache.slot("dev")
            existing = slot / "lib"
            existing.write_bytes(b"1" * 8192)
            before = usage(slot)
            (slot / "lib-reused").hardlink_to(existing)
            self.assertEqual(usage(slot), before)
            outside = self.folder / "outside"
            outside.hardlink_to(slot / OWNER)
            self.assertEqual(self.cache.prune(apply=True, limit=0)["preserved"], ["dev"])
            self.assertTrue(existing.is_file())

    def test_nested_mount_protected_before_walking(self):
        from unittest.mock import mock_open
        with self.cache.session():
            dev = self.cache.slot("dev")
            mounts = f"1 2 1:1 / {dev}/sub rw - ext4 /dev/none rw\n"
            with patch("builtins.open", mock_open(read_data=mounts)):
                with patch("build_cache.usage", side_effect=AssertionError("traversed a mount")):
                    report = self.cache.prune(apply=True, limit=0)
            self.assertEqual(report["preserved"], ["dev"])
            self.assertTrue(dev.is_dir())

    def test_single_writer_including_live_child_and_interrupted_work(self):
        with self.cache.session():
            tmp = self.root / "run-broken00"
            tmp.mkdir()
            (tmp / OWNER).write_text(tmp.name)
            child = subprocess.Popen([sys.executable, "-c", "input()"], stdin=subprocess.PIPE,
                                     pass_fds=(self.cache.lock_fd,))
        try:
            with self.assertRaises(RuntimeError):
                with BuildCache(self.root).session():
                    self.fail("another process owns the lock")
            self.assertTrue(tmp.exists())
        finally:
            child.communicate(b"done\n", timeout=10)
        with self.cache.session():
            self.cache.prune(apply=True)
        self.assertFalse(tmp.exists())


if __name__ == "__main__":
    unittest.main()
