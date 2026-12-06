#!/usr/bin/env python3
"""Fails when a C library built from source has different versions or SHA-256 in the files that build it.

    python3 tools/check-versions.py [<repository folder>]   (default: the one this script is in)

libde265, dav1d and ImageMagick are built at the same version for the AppImage
(tools/build-appimage.sh), the Flatpak (its manifest) and, for dav1d, the video engine
(tools/build-mpv-linux.sh); ImageMagick's version is also the official Windows build's
(.github/actions/windows-deps) and that of the ImageMagick component for Windows (src/component.rs,
MAGICK_WINDOWS: the same version and a build number of ours, "7.1.2-36-1"). OCCT, the CAD engine, is built from the same archive on Linux and
Windows. Each file writes its own version and SHA-256: nothing else kept them the same (audit 7.14).
Run by check.yml at every push.
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(sys.argv[1]) if len(sys.argv) > 1 else pathlib.Path(__file__).resolve().parent.parent
APPIMAGE = "tools/build-appimage.sh"
MPV = "tools/build-mpv-linux.sh"
FLATPAK = "flatpak/io.github.IoSonoPiero.EyeCanSee.yml"
WINDOWS = ".github/actions/windows-deps/action.yml"
COMPONENT = "src/component.rs"
OCCT_LINUX = "tools/build-occt-linux.sh"
OCCT_WINDOWS = "tools/build-occt-windows.ps1"


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def shell(path, name):
    """`NAME=value` in a script (several can share a line: `DE265=1.1.3 DAV1D=1.5.5`)."""
    m = re.search(rf"(?:^|\s){name}=([^\s]+)", read(path), re.M)
    if not m:
        sys.exit(f"::error file={path}::{name}= not found")
    return m[1].strip("\"'")


def powershell(path, name):
    m = re.search(rf"\${name} = \"([^\"]+)\"", read(path))
    if not m:
        sys.exit(f"::error file={path}::${name} not found")
    return m[1]


def flatpak(url_pattern):
    """Version (the pattern's group) and SHA-256 of the manifest's source whose url matches."""
    m = re.search(rf"url: \S*{url_pattern}\S*\s+sha256: ([0-9a-f]{{64}})", read(FLATPAK))
    if not m:
        sys.exit(f"::error file={FLATPAK}::no source matching {url_pattern}")
    return m[1], m[2]


def windows_im():
    m = re.search(r'"IM_VERSION=([^"]+)"', read(WINDOWS))
    if not m:
        sys.exit(f"::error file={WINDOWS}::IM_VERSION not found")
    return m[1]


def component_im():
    """ImageMagick's version in the component for Windows: its own, less our build number (audit C.11:
    IM_VERSION could go up without the component that the program downloads)."""
    m = re.search(r'const MAGICK_WINDOWS: Component = Component \{[^}]*?version: "([^"]+)-\d+"', read(COMPONENT))
    if not m:
        sys.exit(f"::error file={COMPONENT}::the version of MAGICK_WINDOWS not found")
    return m[1]


def main():
    # Each library: its (version, SHA-256) or (version, None) in every file that has it.
    libs = {
        "libde265": {
            APPIMAGE: (shell(APPIMAGE, "DE265"), shell(APPIMAGE, "DE265_SHA256")),
            FLATPAK: flatpak(r"libde265/archive/refs/tags/v([^/]+)\.tar\.gz"),
        },
        "dav1d": {
            APPIMAGE: (shell(APPIMAGE, "DAV1D"), shell(APPIMAGE, "DAV1D_SHA256")),
            MPV: (shell(MPV, "DAV1D"), shell(MPV, "DAV1D_SHA256")),
            FLATPAK: flatpak(r"dav1d/([^/]+)/dav1d-"),
        },
        "ImageMagick": {
            APPIMAGE: (shell(APPIMAGE, "IM"), shell(APPIMAGE, "IM_SHA256")),
            FLATPAK: flatpak(r"ImageMagick/archive/refs/tags/([^/]+)\.tar\.gz"),
            WINDOWS: (windows_im(), None),
            COMPONENT: (component_im(), None),
        },
        "OCCT": {
            OCCT_LINUX: (shell(OCCT_LINUX, "TAG"), shell(OCCT_LINUX, "OCCT_SHA256")),
            OCCT_WINDOWS: (powershell(OCCT_WINDOWS, "Tag"), powershell(OCCT_WINDOWS, "OcctSha256").lower()),
        },
    }
    bad = 0
    for lib, where in libs.items():
        for what, i in (("version", 0), ("SHA-256", 1)):
            seen = {path: v[i] for path, v in where.items() if v[i] is not None}
            if len(set(seen.values())) > 1:
                bad += 1
                listed = ", ".join(f"{v} in {p}" for p, v in seen.items())
                print(f"::error::{lib}: not the same {what} everywhere: {listed}")
        print(f"{lib} {next(iter(where.values()))[0]}: {', '.join(where)}")
    if bad:
        sys.exit(1)


main()
