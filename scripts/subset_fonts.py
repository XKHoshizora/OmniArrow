"""Rebuild the small offline UI fallbacks from pinned upstream Noto fonts.

Run with Python 3.11+ and fonttools 4.60.2. The input directory must contain
SC.ttf, JP.ttf, SC-OFL.txt and JP-OFL.txt as described in locales/README.md.
No system font files, device names or user data are used.
"""
import argparse
import hashlib
import json
from pathlib import Path
import tempfile

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

ROOT = Path(__file__).resolve().parents[1]
SOURCE = {
    "SC": "a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da",
    "JP": "c2f3b4d463500a2ddcd3849cded1fceeb9fd6d1c32e6cbecd568453ba50fc68f",
}
OFL = "1c05c68c34f9708415aada51f17e1b0092d2cea709bf4a94cd38114f9e73d7d9"


def verified(path, digest):
    raw = path.read_bytes()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError(f"unexpected font input {path.name}")
    return raw


def subset_locale(directory, tag, characters, output):
    path = directory / f"{tag}.ttf"
    verified(path, SOURCE[tag])
    font = TTFont(path, recalcTimestamp=False)
    options = subset.Options()
    options.layout_features = []
    options.hinting = False
    options.name_IDs += [0, 13, 14]
    options.drop_tables += ["BASE", "vhea", "vmtx", "VORG"]
    collect = subset.Subsetter(options=options)
    collect.populate(text=characters)
    collect.subset(font)
    instantiateVariableFont(font, {"wght": 500}, inplace=True)
    family = f"Omni Arrow Fallback {tag}"
    for record in font["name"].names:
        if record.nameID in (1, 3, 4, 6, 16):
            record.string = (family.replace(" ", "") if record.nameID == 6 else family).encode(
                record.getEncoding()
            )
    dest = output / f"{tag}.ttf"
    font.save(dest)
    codes = TTFont(dest).getBestCmap()
    missing = set(map(ord, characters)) - codes.keys()
    if missing:
        raise ValueError(f"{tag}: missing {sorted(missing)}")
    print(tag, len(codes), "code points,", dest.stat().st_size, "bytes")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sources", type=Path)
    args = parser.parse_args()
    messages = json.loads((ROOT / "locales/messages.json").read_text("utf8"))
    dest = ROOT / "locales/fonts"
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp)
        for tag, index in [("SC", 0), ("JP", 2)]:
            text = ("简体中文" if tag == "SC" else "日本語") + "".join(
                row[index] for row in messages.values()
            )
            glyphs = "".join(sorted({c for c in text if ord(c) >= 0x3000}))
            license_text = verified(args.sources / f"{tag}-OFL.txt", OFL)
            (out / "OFL.txt").write_bytes(license_text)
            subset_locale(args.sources, tag, glyphs, out)
        dest.mkdir(parents=True, exist_ok=True)
        for path in out.iterdir():
            (dest / path.name).write_bytes(path.read_bytes())


if __name__ == "__main__":
    main()
