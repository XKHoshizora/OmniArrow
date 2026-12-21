"""Build-time documentation checks. No user configuration or network access."""
from html.parser import HTMLParser
import os
from pathlib import Path
import posixpath
import shlex
import tempfile
import unittest
from unittest.mock import patch

import package


class ReadmeLinks(HTMLParser):
    """Collect the HTML links that Markdown link checks cannot see."""

    def __init__(self):
        super().__init__()
        self.targets = set()
        self.stills = set()

    def handle_starttag(self, tag, attrs):
        attributes = dict(attrs)
        if tag == "source" and attributes.get("media") == "(prefers-reduced-motion: reduce)":
            self.stills.add(attributes.get("srcset"))
        for key, value in attrs:
            if key in ("href", "src") and value:
                self.targets.add(value)


class DocumentationTests(unittest.TestCase):
    def test_all_readme_languages_work_offline(self):
        files = package.documentation("1.2.3")
        for name, links in {
            "README.md": ["README.zh-CN.md", "docs/README.ja.md", "docs/README.en.md",
                          "docs/console.en.png", "docs/board-demo.gif", "docs/desk.svg", "docs/pairing.svg"],
            "README.zh-CN.md": ["README.md", "docs/README.ja.md", "docs/console.png"],
            "docs/README.ja.md": ["../README.md", "../README.zh-CN.md", "console.ja.png"],
            "docs/README.en.md": ["../README.md", "../README.zh-CN.md", "console.en.png"],
        }.items():
            page = files[name].decode()
            html = ReadmeLinks()
            html.feed(page)
            for target in html.targets | html.stills:
                if target.startswith(("https://", "#")):
                    continue
                dest = posixpath.normpath(posixpath.join(posixpath.dirname(name), target.split("#")[0]))
                self.assertIn(dest, files, name)
            for link in links:
                with self.subTest(name=name, link=link):
                    self.assertTrue(link in html.targets or f"]({link})" in page)
        self.assertIn(b"/blob/v1.2.3/docs/verification-", files["README.md"])
        self.assertIn(b"](docs/screen-row.png)", files["README.md"])
        self.assertIn(b"](docs/updates.md)", files["README.md"])
        self.assertIn(b"](updates.png)", files["docs/updates.md"])
        self.assertIn(b"/blob/v1.2.3/src/update/public-key.hex", files["docs/updates.md"])

    def test_link_motion_examples_are_available_offline_in_each_language(self):
        files = package.documentation("1.2.3")
        for mode in ("breathe", "still", "traffic"):
            path = f"docs/link-{mode}.svg"
            svg = files[path].decode()
            if mode == "still":
                self.assertNotIn("@keyframes", svg)
            else:
                self.assertIn("@media (prefers-reduced-motion: no-preference)", svg)
                self.assertIn("@keyframes", svg)
                fallback = path.replace(".svg", "-still.svg")
                self.assertNotIn(b"@keyframes", files[fallback])
            for name in ("README.md", "README.zh-CN.md", "docs/README.en.md", "docs/README.ja.md"):
                with self.subTest(mode=mode, guide=name):
                    html = ReadmeLinks()
                    html.feed(files[name].decode())
                    base = posixpath.dirname(name) or "."
                    self.assertIn(posixpath.relpath(path, base), html.targets)
                    if mode != "still":
                        self.assertIn(posixpath.relpath(fallback, base), html.stills)

    def test_static_desk_illustration_matches_the_animated_one(self):
        # Redirects can lose SVG fragment state. Keep an independent, motion-free image.
        art = (package.ROOT / "docs/desk.svg").read_text(encoding="utf-8")
        before, start, motion = art.partition('  <style id="motion">')
        animations, end, after = motion.partition("  </style>\n")
        self.assertTrue(start and end)
        self.assertIn("@keyframes", animations)
        still = (package.ROOT / "docs/desk-still.svg").read_text(encoding="utf-8")
        self.assertNotIn("@keyframes", still)
        self.assertEqual(still, before + after)

    def test_homepage_download_buttons_match_text_links(self):
        downloads = set()
        for name, linux_heading in [
            ("README.md", "## Install"),
            ("README.zh-CN.md", "### Linux 选包"),
            ("docs/README.ja.md", "## インストール"),
        ]:
            with self.subTest(name=name):
                page = (package.ROOT / name).read_text(encoding="utf-8")
                html = ReadmeLinks()
                html.feed(page)
                hero = posixpath.relpath("docs/desk.svg", posixpath.dirname(name) or ".")
                self.assertIn(hero, html.targets)
                self.assertIn(hero.replace("desk.svg", "desk-still.svg"), html.stills)
                for platform in ("windows", "macos", "linux"):
                    icon = posixpath.relpath(f"docs/get-{platform}.svg", posixpath.dirname(name) or ".")
                    self.assertIn(icon, html.targets)
                self.assertIn(linux_heading, page.splitlines())
                slug = linux_heading.split(" ", 1)[1].lower().replace(" ", "-")
                self.assertIn(f"#{slug}", html.targets)
                buttons = {url for url in html.targets if "/releases/download/" in url}
                self.assertEqual(len(buttons), 2)
                for url in buttons:
                    self.assertIn(f"]({url})", page)
                downloads.update(buttons)
        self.assertEqual(len(downloads), 2, "All languages should offer the same two direct downloads")

    def test_checksum_examples_match_the_download_names(self):
        page = (package.ROOT / "docs/troubleshooting.md").read_text(encoding="utf-8")
        blocks = page.split("\n## 中文")[0].split("```sh\n")[1:]
        self.assertEqual(len(blocks), 2)
        for block in blocks:
            checksum, lookup = block.split("```", 1)[0].strip().splitlines()
            archive = shlex.split(checksum)[-1]
            self.assertEqual(shlex.split(lookup), ["grep", "-F", f"  {archive}", "SHA256SUMS.txt"])

    def test_debian_payload_includes_the_same_offline_assets(self):
        docs = package.documentation("1.2.3")
        files = {**docs, "omniarrow": b"exe", "THIRD-PARTY-NOTICES.txt": b"licenses"}

        def inspect(args, check):
            self.assertTrue(check)
            root = Path(args[-2])
            if os.name == "posix":
                for directory, _, _ in os.walk(root):
                    self.assertEqual(Path(directory).stat().st_mode & 0o777, 0o755)
                self.assertEqual((root / "usr/bin/omniarrow").stat().st_mode & 0o777, 0o755)
                self.assertEqual((root / "DEBIAN/control").stat().st_mode & 0o777, 0o644)
            control = (root / "DEBIAN/control").read_text(encoding="utf-8")
            self.assertIn("Recommends: xdg-utils,", control)
            offline = root / "usr/share/doc/omniarrow"
            for name, expected in docs.items():
                self.assertEqual((offline / name).read_bytes(), expected, name)
            self.assertEqual((root / "usr/bin/omniarrow").read_bytes(), b"exe")
            self.assertFalse((offline / "omniarrow").exists())
            self.assertIn(b"licenses", (offline / "copyright").read_bytes())

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for source in ("scripts/omniarrow.desktop", "web/dist-native/omniarrow.png"):
                (root / source).parent.mkdir(parents=True, exist_ok=True)
                (root / source).touch()
            with patch.object(package, "ROOT", root), patch.object(
                package.subprocess, "run", side_effect=inspect
            ) as pack:
                previous = os.umask(0o077)
                try:
                    package.debian(root, "1.2.3", "linux-x64", files)
                finally:
                    os.umask(previous)
                pack.assert_called_once()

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
