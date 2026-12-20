"""Prepare and read back the two native Finder targets on the image itself."""
import shutil
import struct

from release_macos import APP, HERE, require, run

WIDTH, HEIGHT = 672, 416
# Finder stores outer window bounds. Reserve the title bar outside the artwork.
TITLE_BAR = 32
LEFT, AXIS, SIZE = 166, 158, 120
POSITIONS = {APP: (LEFT, AXIS), "Applications": (WIDTH - LEFT, AXIS)}
BACKGROUND = ".background.tiff"
VOLUME_ICON = ".VolumeIcon.icns"
LAYOUT = ".DS_Store"
WINDOW = {
    "WindowBounds": "{{120, 120}, {%d, %d}}" % (WIDTH, HEIGHT + TITLE_BAR),
    "ShowStatusBar": False, "ShowTabView": False, "ShowToolbar": False,
    "ShowPathbar": False, "ShowSidebar": False, "ContainerShowSidebar": False,
    "PreviewPaneVisibility": False, "SidebarWidth": 0,
}
ICONS = {
    "viewOptionsVersion": 1, "backgroundType": 2, "arrangeBy": "none",
    # Finder also requires these channels when the background is an image.
    "backgroundColorRed": 1.0, "backgroundColorGreen": 1.0, "backgroundColorBlue": 1.0,
    "gridOffsetX": 0.0, "gridOffsetY": 0.0, "gridSpacing": 100.0,
    "showIconPreview": True, "showItemInfo": False, "labelOnBottom": True,
    "textSize": 14.0, "iconSize": float(SIZE), "scrollPositionX": 0.0, "scrollPositionY": 0.0,
}


def libraries():
    # The other release commands and off-Mac tests need no Finder dependencies.
    try:
        from ds_store import DSStore
        from mac_alias import Alias
    except ImportError as exc:
        raise SystemExit("Install the pinned build tools in requirements-dmg.txt first.") from exc
    return DSStore, Alias


def brand_file():
    if (HERE / "brand.rgba").is_file():
        return HERE / "brand.rgba"
    return HERE.parent / "web/dist-native/brand.rgba"


def artwork(stage, work, version):
    libraries()
    run("/usr/bin/xcrun", "swift", HERE / "dmg_background.swift", work, brand_file(), version,
        str(WIDTH), str(HEIGHT), str(AXIS), str(LEFT))
    one, two = work / "guide.png", work / "guide@2x.png"
    for scale, path in ((1, one), (2, two)):
        with path.open("rb") as f:
            head = f.read(24)
        require(head[:8] == b"\x89PNG\r\n\x1a\n" and head[12:16] == b"IHDR"
                and head[16:24] == struct.pack(">II", WIDTH * scale, HEIGHT * scale),
                "Unexpected DMG artwork dimensions")
    run("/usr/bin/tiffutil", "-cathidpicheck", one, two, "-out", stage / BACKGROUND)
    shutil.copyfile(stage / APP / "Contents/Resources/OmniArrow.icns", stage / VOLUME_ICON)


def write_store(path, alias):
    store, _ = libraries()
    with store.open(str(path), "w+") as ds:
        ds["."]["vSrn"] = ("long", 1)
        ds["."]["icvl"] = ("type", b"icnv")
        ds["."]["bwsp"] = WINDOW
        ds["."]["icvp"] = dict(ICONS, backgroundImageAlias=alias)
        for name, point in POSITIONS.items():
            ds[name]["Iloc"] = point


def arrange(mount, label):
    _, alias = libraries()
    # File IDs and volume creation time must refer to the final HFS+ volume.
    # Keep the builder's temporary directory out of the Finder alias.
    ref = alias.for_file(str((mount / BACKGROUND).resolve(strict=True)))
    ref.volume.posix_path = "/Volumes/" + label
    ref.target.folder_name = label
    write_store(mount / LAYOUT, ref.to_bytes())
    run("/usr/bin/xcrun", "SetFile", "-a", "C", mount)


def read_store(path):
    store, _ = libraries()
    with store.open(str(path), "r") as ds:
        require(ds["."]["icvl"] == (b"type", b"icnv") and ds["."]["bwsp"] == WINDOW,
                "Expected an icon view with the installation window bounds")
        for name, point in POSITIONS.items():
            require(ds[name]["Iloc"] == point, "Unexpected Finder position for " + name)
        options = ds["."]["icvp"]
        alias = options.pop("backgroundImageAlias", None)
        require(options == ICONS and isinstance(alias, bytes) and alias, "Missing Finder artwork")
        return alias


def verify_volume_icon(mount):
    # macOS Python does not expose Linux's os.getxattr. FinderInfo has a
    # fixed 32-byte layout with the big-endian Finder flags at offset 8.
    raw = run("/usr/bin/xattr", "-px", "com.apple.FinderInfo", mount)
    info = bytes.fromhex(raw)
    require(len(info) == 32 and int.from_bytes(info[8:10], "big") & 0x400,
            "Volume icon flag missing")


def verify(mount, label, expected_art):
    _, alias = libraries()
    visible = {path.name for path in mount.iterdir() if not path.name.startswith(".")}
    require(visible == set(POSITIONS), "Expected only Omni Arrow and Applications in Finder")
    for name in (LAYOUT, BACKGROUND, VOLUME_ICON):
        p = mount / name
        require(not p.is_symlink() and p.is_file(), "Missing DMG resource " + name)
    if expected_art is not None:
        require((mount / BACKGROUND).read_bytes() == expected_art, "Mounted DMG artwork changed")
    icon = mount / APP / "Contents/Resources/OmniArrow.icns"
    require((mount / VOLUME_ICON).read_bytes() == icon.read_bytes(), "Incorrect volume icon")
    verify_volume_icon(mount)
    ref = alias.from_bytes(read_store(mount / LAYOUT))
    require(ref.volume.name == label and ref.volume.posix_path == "/Volumes/" + label
            and ref.target.posix_path == "/" + BACKGROUND and ref.target.filename == BACKGROUND
            and ref.target.cnid == (mount / BACKGROUND).stat().st_ino,
            "Finder background does not point to this disk image")
