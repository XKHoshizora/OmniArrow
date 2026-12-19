"""Build-time documentation checks. No user configuration or network access."""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import package


class DocumentationTests(unittest.TestCase):
    def test_bundled_translations_stay_local_and_source_links_follow_the_tag(self):
        files = {
            "docs/start.md": (
                "[日本語](README.ja.md#start) · [中文](../README.md) · "
                "[font](../src/font.rs#metrics) · [web](https://example.org/) · [here](#here)"
            ).encode(),
            "docs/README.ja.md": "# はじめに".encode(),
            "README.md": "# 上手".encode(),
            "logo.png": b"\xff",
        }
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "src").mkdir()
            (root / "src/font.rs").touch()
            with patch.object(package, "ROOT", root):
                package.packaged_docs(files, "1.2.3")
        page = files["docs/start.md"].decode()
        self.assertIn("[日本語](README.ja.md#start)", page)
        self.assertIn("[中文](../README.md)", page)
        self.assertIn("[font](https://github.com/XKHoshizora/OmniArrow/blob/v1.2.3/src/font.rs#metrics)", page)
        self.assertIn("[web](https://example.org/)", page)
        self.assertIn("[here](#here)", page)
        self.assertEqual(files["logo.png"], b"\xff")

    def test_missing_file_or_reference_outside_the_project_fails_packaging(self):
        for link in ("missing-page.md", "../../LICENSE", "/README.md"):
            with self.subTest(link=link), self.assertRaises(ValueError):
                package.packaged_docs({"docs/start.md": f"[Page]({link})".encode()}, "1.2.3")


if __name__ == "__main__":
    unittest.main()
