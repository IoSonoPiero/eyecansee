#!/usr/bin/env python3
"""The add-ons the program downloads (src/component.rs), for the CI's tests on Windows (CIMPV,
Piero 9/12/2026) and on Linux (tools/build-appimage.sh --check): the same files from the
`components` release, with the same SHA-256 the program has written in it, read from component.rs
itself so they follow every update.

  ci-components.py key  <os> <NAME>...                 the cache key (the SHA-256s) in GITHUB_OUTPUT
  ci-components.py install <os> <cache> <dest> <NAME>...

<os> is `windows` or `linux` (the `#[cfg]` of the constant), NAME a constant of component.rs
(VIDEO, FFMPEG). `install` downloads each archive into <cache> unless it is there, checks its size
and SHA-256 (also when it comes from the cache), and unpacks it where the program puts it,
<dest>/<kind>-<version>/ (<dest> is the components folder, `component::dir`): as the program's
`untar`, only the plain files at the top of the archive. Each folder is written to GITHUB_OUTPUT
as `<name>=<folder>` (lower case). Any difference is an error, and nothing of it is unpacked.
"""

import gzip
import hashlib
import os
import re
import shutil
import sys
import tarfile
import urllib.request
from pathlib import Path

SOURCE = Path(__file__).resolve().parent.parent / "src" / "component.rs"
BLOCK = re.compile(
    r"#\[cfg\((windows|not\(windows\))\)\]\s*pub const (\w+): Option<Component> = Some\(Component \{(.*?)\}\);",
    re.S,
)


def components(os_name, names):
    """The constants `names` of component.rs for `os_name`, as dicts; every one must be there."""
    cfg = "windows" if os_name == "windows" else "not(windows)"
    found = {}
    for m in BLOCK.finditer(SOURCE.read_text(encoding="utf-8")):
        if m.group(1) != cfg or m.group(2) not in names:
            continue
        body = m.group(3)
        c = dict(re.findall(r'(\w+): "([^"]*)"', body))
        c["archive"] = re.search(r"archive: true", body) is not None
        c["size"] = int(re.search(r"size: ([\d_]+)", body).group(1).replace("_", ""))
        for field in ("kind", "version", "file", "url", "sha256"):
            if field not in c:
                sys.exit(f"::error::{m.group(2)} in component.rs: no {field}")
        found[m.group(2)] = c
    missing = [n for n in names if n not in found]
    if missing:
        sys.exit(f"::error::not found in component.rs for {os_name}: {', '.join(missing)}")
    return [found[n] for n in names]


def output(line):
    path = os.environ.get("GITHUB_OUTPUT")
    if path:
        with open(path, "a", encoding="utf-8") as f:
            f.write(line + "\n")
    print(line)


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def fetch(c, cache):
    """The checked download of `c` in `cache`: taken from there when it matches, else downloaded."""
    gz = cache / c["url"].rsplit("/", 1)[1]
    if gz.is_file() and gz.stat().st_size == c["size"] and sha256(gz) == c["sha256"]:
        print(f"{gz.name}: from the cache, SHA-256 matches")
        return gz
    part = gz.with_name(gz.name + ".part")
    with urllib.request.urlopen(c["url"], timeout=120) as r, open(part, "wb") as f:
        shutil.copyfileobj(r, f, 1 << 20)
    size, got = part.stat().st_size, sha256(part)
    if size != c["size"] or got != c["sha256"]:
        part.unlink()
        sys.exit(f"::error::{gz.name}: {size} bytes, SHA-256 {got}; component.rs wants {c['size']} bytes, {c['sha256']}")
    part.replace(gz)
    print(f"{gz.name}: downloaded, SHA-256 matches")
    return gz


def unpack(c, gz, into):
    """`gz` unpacked into `into` as the program does: the plain top-level files of the tar, or the
    file itself without `archive`; `c["file"]` must be among them."""
    shutil.rmtree(into, ignore_errors=True)
    into.mkdir(parents=True)
    if c["archive"]:
        with tarfile.open(gz, "r:gz") as tar:
            for m in tar:
                name = m.name.removeprefix("./")
                if m.isfile() and name and "/" not in name and "\\" not in name and ":" not in name:
                    with tar.extractfile(m) as src, open(into / name, "wb") as dst:
                        shutil.copyfileobj(src, dst, 1 << 20)
    else:
        with gzip.open(gz, "rb") as src, open(into / c["file"], "wb") as dst:
            shutil.copyfileobj(src, dst, 1 << 20)
    if not (into / c["file"]).is_file():
        sys.exit(f"::error::{c['file']} is missing from {gz.name}")
    (into / c["file"]).chmod(0o755)  # as the program does on Linux; nothing changes on Windows
    print(f"{c['kind']}: {', '.join(sorted(p.name for p in into.iterdir()))} in {into}")


def main(args):
    if len(args) >= 3 and args[0] == "key":
        found = components(args[1], args[2:])
        output("key=components-" + args[1] + "-" + "-".join(c["sha256"][:16] for c in found))
    elif len(args) >= 5 and args[0] == "install":
        os_name, cache, dest, names = args[1], Path(args[2]), Path(args[3]), args[4:]
        cache.mkdir(parents=True, exist_ok=True)
        for name, c in zip(names, components(os_name, names)):
            into = dest / f"{c['kind']}-{c['version']}"
            unpack(c, fetch(c, cache), into)
            output(f"{name.lower()}={into}")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
