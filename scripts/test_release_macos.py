"""Release control-flow tests. All Apple commands are simulated, including uploads."""
from contextlib import redirect_stdout
from io import StringIO
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import release_macos as release


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.archive = self.root / "preview.zip"
        self.identities = '  1) ' + 'A' * 40 + ' "Developer ID Application: Example (TESTTEAM01)"'
        self.status = "Accepted"
        self.calls = []

    def simulate(self, *args):
        tool = Path(args[0]).name
        self.calls.append((tool, *args[1:]))
        if tool == "security":
            return self.identities
        if tool == "lipo":
            self.assertEqual(args[1], "-archs")
            return "x86_64 arm64\n"
        if tool == "ditto" and "-c" in args:
            args[-1].write_bytes(args[-1].name.encode())
        if tool == "xcrun" and args[1:3] == ("notarytool", "submit"):
            return json.dumps({"status": self.status, "id": "simulated"})
        return ""

    def exercise(self, action, selected=None):
        with patch.object(release, "inspect_archive", return_value=("0.1.1", b"preview")), \
                patch.object(release.sys, "platform", "darwin"), \
                patch.object(release, "run", side_effect=self.simulate), redirect_stdout(StringIO()):
            release.process(self.archive, action, "OmniArrow", selected)

    def test_check_stays_local(self):
        self.exercise("check")
        self.assertFalse(any("submit" in c or "--sign" in c for c in self.calls))
        self.assertEqual(list(self.root.iterdir()), [])

    def test_verify_both_architectures_in_either_order(self):
        for archs in ("arm64 x86_64\n", "x86_64 arm64\n"):
            with patch.object(release, "run", side_effect=[archs, ""]) as run:
                release.verify(self.root)
                self.assertEqual(run.call_count, 2)
        for archs in ("", "arm64", "x86_64", "arm64 arm64", "arm64 x86_64 i386"):
            with patch.object(release, "run", return_value=archs), self.assertRaises(SystemExit):
                release.verify(self.root)

    def test_reject_missing_wrong_and_ambiguous_identities(self):
        first = self.identities
        for ids in ("", first.replace("Developer ID Application", "Developer ID Installer"),
                    first + "\n" + first.replace("A" * 40, "B" * 40)):
            self.identities = ids
            with self.assertRaises(SystemExit):
                self.exercise("notarize")
        self.assertFalse(any("submit" in c or "--sign" in c for c in self.calls))

    def test_sign_only_never_submits(self):
        self.exercise("sign", "a" * 40)
        command = next(c for c in self.calls if "--sign" in c)
        self.assertIn("runtime", command)
        self.assertIn("--timestamp", command)
        self.assertFalse(any("submit" in c for c in self.calls))
        self.assertEqual(len(list(self.root.glob("*-signed.zip"))), 1)

    def test_never_emit_an_unapproved_package(self):
        for self.status in ("Invalid", "In Progress", None):
            with self.assertRaises(SystemExit):
                self.exercise("notarize")
        self.assertFalse(any("staple" in c for c in self.calls))
        self.assertEqual(list(self.root.iterdir()), [])

    def test_accepted_staples_repacks_and_checks_final_app(self):
        self.exercise("notarize")
        output, = self.root.glob("*-notarized.zip")
        self.assertEqual(output.read_bytes(), b"stapled.zip")
        self.assertTrue(any("validate" in c for c in self.calls))
        self.assertEqual(self.calls[-1][0], "spctl")
        with self.assertRaises(SystemExit):
            self.exercise("notarize")
        self.assertEqual(sum("submit" in c for c in self.calls), 1)

    def test_failed_gatekeeper_assessment_stops_release(self):
        original = self.simulate

        def fail(*args):
            if args[0] == "/usr/sbin/spctl":
                raise subprocess.CalledProcessError(1, args)
            return original(*args)

        self.simulate = fail
        with self.assertRaises(subprocess.CalledProcessError):
            self.exercise("notarize")
        self.assertEqual(list(self.root.iterdir()), [])


if __name__ == "__main__":
    unittest.main()
