"""Exercise the DMG publication gates without Apple credentials or uploads."""
from contextlib import redirect_stdout
from importlib.util import find_spec
from io import StringIO
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import package_dmg as dmg


class ImageTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.base = "OmniArrow-0.1.1-macos-universal"
        self.preview = self.root / (self.base + ".zip")
        self.final = self.root / (self.base + "-notarized.dmg")
        self.pending = self.root / (self.base + "-pending.dmg")
        self.accepted_zip = self.root / (self.base + "-notarized.zip")
        self.accepted_zip.write_bytes(b"signed")
        self.calls = []
        self.status = "Accepted"
        self.fail_policy = False
        self.identity = "A" * 40

    def simulate(self, *args):
        self.calls.append(args)
        if args[0] == dmg.DITTO:
            (args[-1] / dmg.APP).mkdir()
        if args[0] == dmg.HDI and args[1] in ("create", "convert"):
            args[-1].write_bytes(args[args.index("-format") + 1].encode())
        if args[:2] == (dmg.XCRUN, "notarytool"):
            return json.dumps({"id": "test-id", "status": self.status})
        if args[:3] == (dmg.XCRUN, "stapler", "staple"):
            args[-1].write_bytes(b"stapled")
        if args[0] == dmg.POLICY and self.fail_policy:
            raise subprocess.CalledProcessError(3, args)
        return ""

    def draw(self, stage, work, version):
        (stage / dmg.dmg_layout.BACKGROUND).write_bytes(b"guide")

    def exercise(self, action="notarize", resume=None):
        with patch.object(dmg.sys, "platform", "darwin"), \
                patch.object(dmg, "inspect_archive", return_value=("0.1.1", b"preview")), \
                patch.object(dmg, "signing_identity", return_value=self.identity) as identity, \
                patch.object(dmg, "verify_app", return_value="executable-hash"), \
                patch.object(dmg, "verify_image") as mounted, \
                patch.object(dmg.dmg_layout, "artwork", side_effect=self.draw), \
                patch.object(dmg.dmg_layout, "arrange") as arrange, \
                patch.object(Path, "symlink_to") as symlink, \
                patch.object(dmg, "run", side_effect=self.simulate), redirect_stdout(StringIO()):
            result = dmg.build(self.preview, action, resume=resume)
            symlink.assert_called_once_with("/Applications", target_is_directory=True)
            if resume:
                arrange.assert_not_called()
            else:
                arrange.assert_called_once()
                self.assertEqual(arrange.call_args.args[1], dmg.volume_name("0.1.1", action == "notarize"))
                self.assertEqual(mounted.call_args.args[-1], b"guide")
            if action == "preview":
                identity.assert_not_called()
            self.assertEqual(mounted.call_count, 2 if action == "notarize" and not resume else 1)
            return result

    def test_preview_stays_local(self):
        result = self.exercise("preview")
        self.assertTrue(result.name.endswith("-preview.dmg"))
        self.assertFalse(any(c[0] in (dmg.SIGN, dmg.XCRUN, dmg.POLICY) for c in self.calls))
        self.assertFalse(self.final.exists())
        disk = [c for c in self.calls if c[0] == dmg.HDI]
        self.assertEqual([c[1] for c in disk], ["create", "attach", "detach", "convert"])
        self.assertIn("UDRW", disk[0])
        self.assertIn("-noautoopen", disk[1])
        self.assertIn("UDZO", disk[3])

    def test_layout_failure_detaches_before_conversion(self):
        with patch.object(dmg, "run", side_effect=self.simulate), \
                patch.object(dmg.dmg_layout, "artwork"), \
                patch.object(dmg.dmg_layout, "arrange", side_effect=OSError("layout")), \
                self.assertRaisesRegex(OSError, "layout"):
            dmg.create_image(self.root / "stage", self.root, "0.1.1", False)
        self.assertEqual(self.calls[-1], (dmg.HDI, "detach", self.root / "Omni Arrow 0.1.1 Preview"))
        self.assertFalse(any("convert" in c for c in self.calls))

    def test_finder_can_display_the_whole_guide(self):
        layout = dmg.dmg_layout
        # Without a complete background color, Finder can silently ignore
        # the whole icon view record, including the picture and icon size.
        for channel in ("Red", "Green", "Blue"):
            self.assertEqual(layout.ICONS["backgroundColor" + channel], 1.0)
        self.assertEqual(layout.ICONS["backgroundType"], 2)
        self.assertEqual(layout.WINDOW["WindowBounds"], "{{120, 120}, {672, 448}}")
        self.assertEqual(layout.HEIGHT + layout.TITLE_BAR, 448)
        left, right = layout.POSITIONS[dmg.APP], layout.POSITIONS["Applications"]
        self.assertEqual(left[1], right[1])
        self.assertEqual(left[0] + right[0], layout.WIDTH)
        self.assertEqual(layout.ICONS["iconSize"], 120)
        self.assertGreater(left[1] - layout.SIZE // 2, 62)
        self.assertLess(left[1] + layout.SIZE // 2 + 34, layout.HEIGHT - 128)

    @unittest.skipUnless(find_spec("ds_store") and find_spec("mac_alias"), "macOS build tools")
    def test_native_finder_records_round_trip_and_reject_moved_icons(self):
        layout = dmg.dmg_layout
        store, _ = layout.libraries()
        path = self.root / layout.LAYOUT
        layout.write_store(path, b"expected image alias")
        self.assertEqual(layout.read_store(path), b"expected image alias")
        with store.open(str(path), "r+") as ds:
            self.assertLess(ds[dmg.APP]["Iloc"][0], ds["Applications"]["Iloc"][0])
            ds["Applications"]["Iloc"] = ds[dmg.APP]["Iloc"]
        with self.assertRaisesRegex(SystemExit, "Unexpected Finder position"):
            layout.read_store(path)

    def test_custom_icon_flag_uses_macos_finder_info(self):
        layout = dmg.dmg_layout
        valid = bytes(8) + b"\x04\x00" + bytes(22)
        with patch.object(layout, "run", return_value=valid.hex(" ", 2) + "\n") as cmd:
            layout.verify_volume_icon(self.root)
            cmd.assert_called_once_with("/usr/bin/xattr", "-px", "com.apple.FinderInfo", self.root)
        for invalid in (bytes(32), valid[:10], bytes(9) + b"\x04" + bytes(22)):
            with self.subTest(data=invalid), patch.object(layout, "run", return_value=invalid.hex()), \
                    self.assertRaisesRegex(SystemExit, "Volume icon flag missing"):
                layout.verify_volume_icon(self.root)

    def test_accepted_validates_after_stapling_and_does_not_overwrite(self):
        self.assertEqual(self.exercise(), self.final)
        self.assertEqual(self.final.read_bytes(), b"stapled")
        self.assertFalse(self.pending.exists())
        self.assertTrue(any("--timestamp" in c and dmg.IMAGE_ID in c for c in self.calls))
        self.assertIn("context:primary-signature", self.calls[-1])
        with self.assertRaises(SystemExit):
            self.exercise()
        self.assertEqual(sum("submit" in c for c in self.calls), 1)

    def test_missing_notarized_zip_stops_before_signing(self):
        self.accepted_zip.unlink()
        with self.assertRaises(SystemExit):
            self.exercise()
        self.assertFalse(self.calls)

    def test_incomplete_keeps_pending_and_resume_does_not_upload_again(self):
        self.status = "In Progress"
        with self.assertRaises(SystemExit):
            self.exercise()
        self.assertTrue(self.pending.is_file())
        self.assertFalse(self.final.exists())
        self.assertFalse(any("staple" in c for c in self.calls))
        with self.assertRaises(SystemExit):
            self.exercise()
        self.status = "Accepted"
        with self.assertRaises(SystemExit):
            self.exercise(resume="different-id")
        self.assertEqual(self.exercise(resume="test-id"), self.final)
        self.assertEqual(sum("submit" in c for c in self.calls), 1)

    def test_gatekeeper_failure_keeps_dmg_out_of_distribution(self):
        self.fail_policy = True
        with self.assertRaises(subprocess.CalledProcessError):
            self.exercise()
        self.assertFalse(self.final.exists())
        self.assertTrue(self.pending.exists())

    def test_broken_install_link_detaches_read_only_mount(self):
        mount = self.root / "mounted"
        with patch.object(dmg, "run", side_effect=self.simulate), self.assertRaises(SystemExit):
            dmg.verify_image(self.pending, mount, "0.1.1", None, "hash")
        self.assertIn("-readonly", self.calls[1])
        self.assertEqual(self.calls[-1], (dmg.HDI, "detach", mount))


if __name__ == "__main__":
    unittest.main()
