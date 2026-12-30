#!/bin/bash
# The PDF engine add-on (#396), downloaded by EyeCanSee the first time it needs a PDF (src/component.rs,
# PDF): our engine program (pdf-engine/: PDFium first, hayro when PDFium cannot open a file) with
# PDFium's library next to it, from the official binaries of bblanchon/pdfium-binaries, and
# LICENSES-PDF.txt with every licence inside. The engine is built in the AppImage's container
# (Ubuntu 22.04, glibc 2.35), so that it runs on older distributions too; libpdfium.so asks for
# glibc 2.16 only. Nothing is uploaded.
# Use: tools/build-pdf-engine-linux.sh [build]   (build: 1, 2... a new archive of the same PDFium)
#   With CARGO_TARGET_DIR set, the build and the archive go there instead of target/.
# Output: <target>/pdf-engine-linux/pdf-engine-linux-x64-<pdfium>-<build>.tar.gz, with the lines
# for src/component.rs printed at the end.
set -euo pipefail
# From the repository's folder wherever it is started: podman mounts it.
cd "$(dirname "$0")/.."
BUILD=${1:-1}
# PDFium chromium/8206 (9/12/2026, pdfium 9469fd74), for the fix of CVE-2026-153142 (2a42d28da2,
# not in chromium/8193 measured on 6/12/2026): the SHA-256 GitHub gives for the release's file. To
# update: version and SHA-256 here and in build-pdf-engine-windows.ps1, then a new `version` in
# src/component.rs; never a file name reused.
PDFIUM=8206
PDFIUM_SHA256=d9a0530e58ba813240eb699ad47c1c699e4dd6f967941b4a76ca1e9e61f38d89
ENGINE=eyecansee-pdf-engine
NAME=pdf-engine-linux-x64-$PDFIUM-$BUILD.tar.gz

if [[ ! -f /.dockerenv && ! -f /run/.containerenv ]]; then
    TARGET=$(realpath -m "${CARGO_TARGET_DIR:-target}")
    mkdir -p "$TARGET/pdf-engine-linux"
    # The engine's last commit goes in LICENSES-PDF.txt (the source the GPL asks for): the same
    # however the branch is moved on top of others. git is not in the container.
    commit=$(git log -1 --format=%H -- pdf-engine)
    [[ -z $(git status --porcelain -- pdf-engine) ]] || commit="$commit (with uncommitted changes)"
    exec podman run --rm -e CARGO_BUILD_JOBS -e COMMIT="$commit" -v "$PWD":/src:z -v "$TARGET":/target:z \
        -v "${APPIMAGE_CACHE:-eyecansee-appimage-cache}":/cache -w /src \
        docker.io/library/ubuntu:22.04 bash tools/build-pdf-engine-linux.sh "$BUILD"
fi

export DEBIAN_FRONTEND=noninteractive CARGO_HOME=/cache/cargo RUSTUP_HOME=/cache/rustup
export CARGO_TARGET_DIR=/target/pdf-engine-linux/build PATH=/cache/cargo/bin:$PATH
apt-get update -qq
apt-get install -y -qq build-essential curl ca-certificates jq >/dev/null
source tools/fetch.sh
# Rust from the AppImage's cache; installed as build-appimage.sh does when the cache is new (the same
# rustup release and SHA-256: change both together), in the version of rust-toolchain.toml.
RUSTUP=1.29.3 RUSTUP_SHA256=b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55
if [[ ! -x /cache/cargo/bin/cargo ]]; then
    fetch https://static.rust-lang.org/rustup/archive/$RUSTUP/x86_64-unknown-linux-gnu/rustup-init \
        $RUSTUP_SHA256 /cache/rustup-init
    chmod +x /cache/rustup-init
    /cache/rustup-init -y --default-toolchain none
    rm /cache/rustup-init
fi
rustup toolchain install --no-self-update

B=$(mktemp -d -p /cache)
# The build folder goes also when the script stops halfway.
trap 'rm -rf "$B"' EXIT
fetch "https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F$PDFIUM/pdfium-linux-x64.tgz" \
    $PDFIUM_SHA256 "$B/pdfium.tgz"
mkdir "$B/pdfium"
tar xzf "$B/pdfium.tgz" -C "$B/pdfium"
grep -qx "BUILD=$PDFIUM" "$B/pdfium/VERSION" || { echo "PDFium's VERSION is not $PDFIUM" >&2; exit 1; }

# Profile `dist` as EyeCanSee's packages: fat LTO, stripped (7.3 MB measured on 6/12/2026).
cargo build --locked --profile dist --manifest-path pdf-engine/Cargo.toml
OUT=$B/out
mkdir "$OUT"
cp "$CARGO_TARGET_DIR/dist/$ENGINE" "$OUT/"
cp "$B/pdfium/lib/libpdfium.so" "$OUT/"
glibc=$(objdump -T "$OUT/$ENGINE" "$OUT/libpdfium.so" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)
echo "== newest glibc asked: $glibc"
echo "== needed"
readelf -d "$OUT/$ENGINE" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | tr '\n' ' '
echo

# Licences, in one flat file (component::untar keeps plain files only, no folders): ours, PDFium's
# and those of what is inside it, the crates of the engine (hayro with the 14 Foxit fonts of PDFium
# and its ICC profiles, pdfium-render...).
pdfium_licences=("$B"/pdfium/licenses/*)
# 18 on 8193 and 8206 (pdfium.txt and 17 of what it contains): one more or less is a change to read first.
[[ ${#pdfium_licences[@]} -eq 18 ]] || { echo "PDFium has ${#pdfium_licences[@]} licence files, not 18: read them" >&2; exit 1; }
PROGRAM=$ENGINE tools/third-party-licenses.sh "$B/crates.txt" --manifest-path pdf-engine/Cargo.toml --locked
interpret=$(jq -r '.packages[] | select(.name == "hayro-interpret") | .manifest_path | sub("/Cargo.toml$"; "")' \
    <(cargo metadata --format-version 1 --locked --manifest-path pdf-engine/Cargo.toml 2>/dev/null) | head -1)
# Without its folder the licence of the ICC profiles would be missing from the archive.
[[ -n $interpret ]] || { echo "hayro-interpret is not among the engine's crates" >&2; exit 1; }
bar=$(printf '=%.0s' {1..78})
{
    echo "EyeCanSee PDF engine ($ENGINE), with PDFium chromium/$PDFIUM"
    echo "$bar"
    echo
    echo "$ENGINE is part of EyeCanSee: GPL-3.0-or-later (the text is in EyeCanSee's LICENSE file)."
    echo "Source: https://github.com/IoSonoPiero/eyecansee, folder pdf-engine/, commit $COMMIT"
    echo "Built by tools/build-pdf-engine-linux.sh."
    echo
    echo "$bar"
    echo "PDFium chromium/$PDFIUM (libpdfium.so), official binary of bblanchon/pdfium-binaries"
    echo "https://github.com/bblanchon/pdfium-binaries/releases/tag/chromium%2F$PDFIUM"
    echo "pdfium-linux-x64.tgz, SHA-256 $PDFIUM_SHA256"
    echo "Source of PDFium: https://pdfium.googlesource.com/pdfium/"
    echo "$bar"
    echo; echo "--- LICENSE (the build scripts of pdfium-binaries)"; cat "$B/pdfium/LICENSE"; echo
    for f in "${pdfium_licences[@]}"; do echo; echo "--- licenses/${f##*/}"; cat "$f"; echo; done
    echo
    echo "$bar"
    echo "ICC profiles inside hayro-interpret (CC0-1.0)"
    echo "$bar"
    for f in README.md CGATS_LICENSE.txt; do echo; echo "--- assets/$f"; cat "$interpret/assets/$f"; echo; done
    echo
    cat "$B/crates.txt"
} > "$OUT/LICENSES-PDF.txt"

tar -C "$OUT" --owner=0 --group=0 --sort=name --mtime=@0 -cf - . | gzip -n -9 > "/target/pdf-engine-linux/$NAME"
# What component.rs reads back: every entry a plain file at the top, names under 100 bytes.
tar -tzf "/target/pdf-engine-linux/$NAME"
ls -la "$OUT"
size=$(stat -c %s "/target/pdf-engine-linux/$NAME")
sha=$(sha256sum "/target/pdf-engine-linux/$NAME" | cut -d' ' -f1)
echo "== for src/component.rs (PDF)"
echo "    version: \"$PDFIUM-$BUILD\","
echo "    url: \"https://github.com/IoSonoPiero/eyecansee/releases/download/components/$NAME\","
echo "    sha256: \"$sha\","
echo "    size: $(rev <<<"$size" | sed 's/[0-9]\{3\}/&_/g; s/_$//' | rev),"
