import tempfile
import unittest
from pathlib import Path
import zipfile
import finish_test as ft


class FinishTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.dist = self.root / "dist"
        self.old = self.root / "target/previous-releases/0.2.9"
        for folder, ver in [(self.dist,"0.3.0"), (self.old,"0.2.9")]:
            folder.mkdir(parents=True)
            exe = folder / "omniarrow.exe"
            exe.write_bytes(ver.encode())
            archive = folder / f"OmniArrow-{ver}-windows-x64.zip"
            with zipfile.ZipFile(archive,"w") as z:
                z.write(exe, archive.stem + "/omniarrow.exe")
            (folder / f"OmniArrow-{ver}-macos-universal-notarized.dmg").write_bytes(b"test")
            (folder / "SHA256SUMS.txt").write_text("".join(
                f"{ft.digest(f)}  {f.name}\n" for f in folder.iterdir()), encoding="ascii")
        self.ok={"windows":"0.3.0"}

    def test_scoped_and_recoverable(self):
        for name in ("device-v1.json","tool.exe","notes.md","key.pem"):
            (self.old / name).write_text("keep")
        plan=ft.audit(self.root,self.ok)
        self.assertEqual(len(plan[2]),2)
        self.assertFalse(ft.audit(self.root,{})[2])
        bin=self.root/"recovery"
        bin.mkdir()
        ft.apply(self.root,self.ok,plan,lambda f:f.rename(bin/f.name))
        self.assertEqual(len(list(bin.iterdir())),2)
        self.assertTrue((self.dist/"omniarrow.exe").is_file())
        self.assertTrue((self.old/"device-v1.json").is_file())
        self.assertTrue((self.old/"tool.exe").is_file())
        self.assertTrue(any(self.old.glob("*.dmg")))
        self.assertFalse(ft.audit(self.root,self.ok)[2])

    def test_failed_or_changed_release(self):
        plan=ft.audit(self.root,self.ok)
        with self.assertRaises(ValueError):
            ft.audit(self.root,{"macos":"0.3.0"})
        (self.dist/"omniarrow.exe").write_bytes(b"changed")
        with self.assertRaises(ValueError):
            ft.apply(self.root,self.ok,plan,self.fail)
        self.assertTrue((self.old/"omniarrow.exe").exists())

    def test_windows_setup_required_from_080(self):
        for p in self.dist.glob("*.zip"):
            p.unlink()
        archive = self.dist / "OmniArrow-0.8.0-windows-x64.zip"
        with zipfile.ZipFile(archive, "w") as z:
            z.write(self.dist / "omniarrow.exe", archive.stem + "/omniarrow.exe")
        sums = self.dist / "SHA256SUMS.txt"

        def refresh():
            sums.write_text("".join(f"{ft.digest(f)}  {f.name}\n"
                                    for f in self.dist.iterdir() if f != sums), encoding="ascii")
        refresh()
        with self.assertRaises(ValueError):
            ft.audit(self.root, {"windows": "0.8.0"})
        setup = self.dist / "OmniArrow-0.8.0-windows-x64-setup.exe"
        setup.write_bytes(b"setup")
        refresh()
        self.assertEqual(ft.audit(self.root, {"windows": "0.8.0"})[1]["windows"], "0.8.0")
        setup.write_bytes(b"different")
        with self.assertRaises(ValueError):
            ft.audit(self.root, {"windows": "0.8.0"})

    def test_unknown_binary_and_newer_work(self):
        (self.old/"omniarrow.exe").write_bytes(b"unknown")
        (self.old/"OmniArrow-9.9.9-windows-x64.zip").write_bytes(b"future")
        plan=ft.audit(self.root,self.ok)
        self.assertEqual(len(plan[2]),1)
        self.assertTrue(all(not n.endswith(".exe") for n in plan[2]))

    def test_nested_stages_and_kits_are_visible_but_never_auto_retired(self):
        for folder in ("release-0.3.1", "candidate2", "incoming", "final12", "unpacked", "build"):
            p = self.root / "target" / "qa-903" / folder
            kit = p / "OmniArrow-0.2.9-mac-signing-kit-v2"
            kit.mkdir(parents=True)
            for item in (kit / "omniarrow", p / (kit.name + ".zip"), p / "Omni Arrow (2).lnk",
                         p / "OmniArrow-0.2.9-windows-x64.zip"):
                item.write_bytes(b"keep")
            (p / "Omni Arrow.app").mkdir()
        current = ft.audit(self.root, self.ok)
        self.assertEqual(len(current[2]), 2)
        for folder in ("release-0.3.1", "candidate2", "incoming", "final12", "unpacked", "build"):
            rel = "target/qa-903/" + folder
            self.assertIn(rel, current[3])
            self.assertIn(rel + "/OmniArrow-0.2.9-mac-signing-kit-v2", current[3])
            self.assertIn(rel + "/OmniArrow-0.2.9-mac-signing-kit-v2.zip", current[3])
            self.assertIn(rel + "/Omni Arrow.app", current[3])
            self.assertIn(rel + "/Omni Arrow (2).lnk", current[3])
            self.assertFalse(any(path.startswith(rel) for path in current[2]))
        self.assertNotIn("dist/omniarrow.exe", current[3])
