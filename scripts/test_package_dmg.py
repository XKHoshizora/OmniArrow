"""Exercise the DMG publication gates without Apple credentials or uploads."""
from contextlib import redirect_stdout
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
        if args[:2] == (dmg.HDI, "create"):
            args[-1].write_bytes(b"UDZO")
        if args[:2] == (dmg.XCRUN, "notarytool"):
            return json.dumps({"id": "test-id", "status": self.status})
        if args[:3] == (dmg.XCRUN, "stapler", "staple"):
            args[-1].write_bytes(b"stapled")
        if args[0] == dmg.POLICY and self.fail_policy:
            raise subprocess.CalledProcessError(3, args)
        return ""

    def exercise(self, action="notarize", resume=None):
        with patch.object(dmg.sys, "platform", "darwin"), \
                patch.object(dmg, "inspect_archive", return_value=("0.1.1", b"preview")), \
                patch.object(dmg, "signing_identity", return_value=self.identity) as identity, \
                patch.object(dmg, "verify_app", return_value="executable-hash"), \
                patch.object(dmg, "verify_image") as mounted, \
                patch.object(Path, "symlink_to") as symlink, \
                patch.object(dmg, "run", side_effect=self.simulate), redirect_stdout(StringIO()):
            result = dmg.build(self.preview, action, resume=resume)
            symlink.assert_called_once_with("/Applications", target_is_directory=True)
            if action == "preview":
                identity.assert_not_called()
            self.assertEqual(mounted.call_count, 2 if action == "notarize" and not resume else 1)
            return result

    def test_preview_stays_local(self):
        result = self.exercise("preview")
        self.assertTrue(result.name.endswith("-preview.dmg"))
        self.assertFalse(any(c[0] in (dmg.SIGN, dmg.XCRUN, dmg.POLICY) for c in self.calls))
        self.assertFalse(self.final.exists())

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
