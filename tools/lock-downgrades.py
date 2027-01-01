#!/usr/bin/env python3
"""Fails when Cargo.lock takes a library back to an older version than before.

    python3 tools/lock-downgrades.py [<git revision>]   (default HEAD: the lock as committed)

Compares the Cargo.lock in the working tree with the one of the revision. A library goes back when
its newest version is older than before, or when a library that stayed the same now takes an older
version of one of its dependencies (2026-11-29: a `cargo update -p curve25519-dalek` moved tempfile
from getrandom 0.4.3 to 0.3.4, both allowed by its ">=0.3, <0.5"). An old duplicate that is no
longer needed and goes away is not going back. A step back that is wanted goes in ALLOWED, with why.
"""
import re
import subprocess
import sys
import tomllib

# "name old -> new": why it is wanted.
ALLOWED = {
    # crypto-common 0.1.7 asks for exactly "=0.14.7" (2026-10-30, the master password).
    "generic-array 0.14.9 -> 0.14.7": "crypto-common pins =0.14.7",
}


def key(version):
    m = re.match(r"(\d+)\.(\d+)\.(\d+)(?:-(.+))?", version)
    # A pre-release comes before its release: 0.8.0-rc.4 < 0.8.0.
    return (int(m[1]), int(m[2]), int(m[3]), 0 if m[4] else 1, m[4] or "")


def parse(text):
    """{name: {versions}}, and {(name, version, dependency): {versions of the dependency}}."""
    packages = tomllib.loads(text).get("package", [])
    versions = {}
    for p in packages:
        versions.setdefault(p["name"], set()).add(p["version"])
    edges = {}
    for p in packages:
        for dep in p.get("dependencies", []):
            name, *rest = dep.split(" ")
            # Without a version, the only one of that name in the lock.
            v = rest[0] if rest and re.match(r"\d", rest[0]) else max(versions[name], key=key)
            edges.setdefault((p["name"], p["version"], name), set()).add(v)
    return versions, edges


def back(before, after):
    """The steps back from the lock `before` to the lock `after`, as "name old -> new" lines."""
    (vb, eb), (va, ea) = parse(before), parse(after)
    out = []
    for name in vb.keys() & va.keys() - {"eyecansee"}:  # its own version is set by hand
        # A version that went away for an older one that came (not a duplicate no longer needed).
        gone, came = vb[name] - va[name], va[name] - vb[name]
        if len(gone) == len(came):
            # Two duplicates that both go forward (zbus 5 and 6): each against its own.
            pairs = zip(sorted(gone, key=key), sorted(came, key=key))
        else:
            pairs = [(max(gone, key=key), min(came, key=key))] if gone and came else []
        out += [f"{name} {old} -> {new}" for old, new in pairs if key(new) < key(old)]
    for edge in eb.keys() & ea.keys():
        old, new = eb[edge], ea[edge]
        newest_down = key(max(new, key=key)) < key(max(old, key=key))
        older_added = [v for v in new - old if key(v) < key(min(old, key=key))]
        if newest_down or older_added:
            dep = edge[2]
            out.append(f"{dep} {','.join(sorted(old, key=key))} -> {','.join(sorted(new, key=key))} (for {edge[0]} {edge[1]})")
    return sorted(out)


def test():
    """`--test`: the cases seen in the history of Cargo.lock."""
    lock = lambda *pkgs: "version = 4\n" + "".join(f'\n[[package]]\nname = "{n}"\nversion = "{v}"\ndependencies = {deps}\n' for n, v, deps in pkgs)
    g3, g4 = ("getrandom", "0.3.4", []), ("getrandom", "0.4.3", [])
    before = lock(g3, g4, ("tempfile", "3.27.0", ["getrandom 0.4.3"]))
    assert back(before, lock(g3, g4, ("tempfile", "3.27.0", ["getrandom 0.3.4"]))) == ["getrandom 0.4.3 -> 0.3.4 (for tempfile 3.27.0)"]
    # A newer duplicate no longer needed goes away with what used it: not a step back.
    two = lock(g3, g4, ("x", "1.0.0", ["getrandom 0.4.3"]), ("y", "1.0.0", ["getrandom 0.3.4"]))
    assert back(two, lock(g3, ("y", "1.0.0", ["getrandom"]))) == []
    # Two duplicates, both forward; and one of them back.
    z = lambda *v: lock(*(("zbus", x, []) for x in v))
    assert back(z("5.19.0", "6.8.0"), z("5.19.2", "6.11.0")) == []
    assert back(z("5.19.0", "6.8.0"), z("5.18.0", "6.11.0")) == ["zbus 5.19.0 -> 5.18.0"]
    # Forward, and a pre-release to its release, are not either.
    assert back(lock(("rsa", "0.10.0-rc.18", [])), lock(("rsa", "0.10.0", []))) == []
    assert back(lock(("a", "1.0.0", [])), lock(("a", "0.9.0", []))) == ["a 1.0.0 -> 0.9.0"]
    print("ok")


def main():
    if sys.argv[1:] == ["--test"]:
        return test()
    rev = sys.argv[1] if len(sys.argv) > 1 else "HEAD"
    before = subprocess.run(["git", "show", f"{rev}:Cargo.lock"], capture_output=True, text=True, check=True).stdout
    with open("Cargo.lock", encoding="utf-8") as f:
        after = f.read()
    found = [b for b in back(before, after) if b.split(" (for ")[0] not in ALLOWED]
    for line in found:
        print(f"Cargo.lock goes back: {line}")
    if found:
        print("Take it forward again (an exact edit of Cargo.lock, checked with `cargo metadata --locked`), or add it to ALLOWED in tools/lock-downgrades.py with why.")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
