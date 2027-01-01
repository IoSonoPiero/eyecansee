#!/bin/bash
# The OCR engine (#507), downloaded by EyeCanSee the first time it reads the text of a page: the
# `tesseract` program, built from Tesseract's and Leptonica's official sources in the AppImage's
# container (Ubuntu 22.04, glibc 2.35), with everything but glibc linked inside. EyeCanSee starts it
# for each page and gives it the picture itself, as a PNG on its standard input.
# - The legacy engine stays (never DISABLED_LEGACY_ENGINE): telling which way a page is turned
#   (--psm 0, osd.traineddata) exists only there.
# - No OpenMP: EyeCanSee runs several pages at once. The AVX2, AVX-512, FMA and SSE 4.1 code stays,
#   chosen when the program starts.
# - Leptonica with zlib, libpng and libjpeg-turbo only: to read the picture and to write a PDF.
# Nothing is uploaded.
# Use: tools/build-tesseract-linux.sh [build]   (build: 1, 2... a new archive of the same Tesseract)
#   JOBS=<n> builds with n jobs instead of one for each processor. With CARGO_TARGET_DIR set, the
#   archive goes there instead of target/.
# Output: <target>/tesseract-linux/tesseract-linux-x64-<tesseract>-<build>.tar.gz (tesseract, pdf.ttf,
# osd.traineddata, LICENSES-TESSERACT.txt), with the lines for src/component.rs printed at the end.
set -euo pipefail
# From the repository's folder wherever it is started: podman mounts it.
cd "$(dirname "$0")/.."
BUILD=${1:-1}
TESSERACT=5.5.6 LEPTONICA=1.87.0 ZLIB=1.4 LIBPNG=1.6.59 LIBJPEG=3.2.2
# What each source must be (tools/fetch.sh). To update a version: its new SHA-256 here, checked
# against what the project publishes, and its security advisories read.
# Tesseract: the tag's archive, for which no hash is published; compared on 1/1/2027 with a clone of
# the tag (commit fd17c671c51d6f752f5497345b8cd789297042a6): the same files.
TESSERACT_SHA256=0344a7f4dee60cb59aa3898537db71e704657e7ed5d1ab3d4abf21f15c8a6cdd
# Leptonica, zlib and libjpeg-turbo: the SHA-256 GitHub gives for the release's file. Leptonica
# 1.87.0 is the newest, and CVE-2026-137063 (l_byteaInitFromStream) has no release with its fix: the
# build stops if that function is in the program.
LEPTONICA_SHA256=c73363397f96eb1295602bf44d708a994ad42046c791bf03ea0505d829bdb6a7
ZLIB_SHA256=02dd159783677a749c04adbdd02b55b8a2bcc7e054f51b76b549199a916ad584
LIBJPEG_SHA256=6d47c2b56790451c118a7a5d6a905c7a0f0ca51ba7adeaf5321f576d95ed385a
# libpng: the one its site publishes (libpng-1.6.59-README.txt).
LIBPNG_SHA256=86a3e4b501f7f50e392c4e456ea158893e9a595b1c63eb88c7bb9f6cf8772dad
# osd.traineddata, which tells how a page is turned: from tessdata_fast at a fixed commit, the same
# file as in the `ocr` release's list.
TESSDATA_FAST=88169441a5a6de8aa40939d709b3db1ab4270774
OSD_SHA256=9cf5d576fcc47564f11265841e5ca839001e7e6f38ff7f7aacf46d15a96b00ff
NAME=tesseract-linux-x64-$TESSERACT-$BUILD.tar.gz

if [[ ! -f /.dockerenv && ! -f /run/.containerenv ]]; then
    TARGET=$(realpath -m "${CARGO_TARGET_DIR:-target}")
    mkdir -p "$TARGET/tesseract-linux"
    exec podman run --rm -e JOBS -v "$PWD":/src:z -v "$TARGET":/target:z \
        -v "${APPIMAGE_CACHE:-eyecansee-appimage-cache}":/cache -w /src \
        docker.io/library/ubuntu:22.04 bash tools/build-tesseract-linux.sh "$BUILD"
fi

export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
# No zlib, libpng or libjpeg from Ubuntu: only ours are there to be linked.
apt-get install -y -qq build-essential cmake ninja-build nasm pkg-config curl ca-certificates >/dev/null
source tools/fetch.sh
JOBS=${JOBS:-$(nproc)}

# Always the same folder, one build at a time in it, as build-mpv-linux.sh: its path may end up in
# the program, and a random one would make every build a different file.
B=/cache/build-tesseract-linux
exec 9> "$B.lock"
flock -n 9 || { echo "Another build is using $B: waiting for it." >&2; flock 9; }
rm -rf "$B"
trap 'rm -rf "$B"' EXIT
mkdir "$B"
P=$B/prefix
# A step's output goes to a log, shown only when it fails.
quiet() { "$@" > "$B/step.log" 2>&1 || { tail -40 "$B/step.log"; exit 1; }; }
# Each function in a section of its own: the linker leaves out those nobody calls.
SECTIONS="-ffunction-sections -fdata-sections"
export PKG_CONFIG_PATH=$P/lib/pkgconfig

fetch https://github.com/madler/zlib/releases/download/v$ZLIB/zlib-$ZLIB.tar.gz $ZLIB_SHA256 "$B/zlib.tar.gz"
fetch https://download.sourceforge.net/libpng/libpng-$LIBPNG.tar.gz $LIBPNG_SHA256 "$B/libpng.tar.gz"
fetch https://github.com/libjpeg-turbo/libjpeg-turbo/releases/download/$LIBJPEG/libjpeg-turbo-$LIBJPEG.tar.gz \
    $LIBJPEG_SHA256 "$B/libjpeg.tar.gz"
fetch https://github.com/DanBloomberg/leptonica/releases/download/$LEPTONICA/leptonica-$LEPTONICA.tar.gz \
    $LEPTONICA_SHA256 "$B/leptonica.tar.gz"
fetch https://github.com/tesseract-ocr/tesseract/archive/refs/tags/$TESSERACT.tar.gz $TESSERACT_SHA256 "$B/tesseract.tar.gz"
fetch https://raw.githubusercontent.com/tesseract-ocr/tessdata_fast/$TESSDATA_FAST/osd.traineddata $OSD_SHA256 "$B/osd.traineddata"
for f in "$B"/*.tar.gz; do tar xzf "$f" -C "$B"; done

cd "$B/zlib-$ZLIB"
CFLAGS="-O3 $SECTIONS" quiet ./configure --static --prefix="$P"
quiet make -j"$JOBS" install

cd "$B/libpng-$LIBPNG"
quiet ./configure --prefix="$P" --disable-shared --disable-tools --disable-tests \
    CPPFLAGS="-I$P/include" LDFLAGS="-L$P/lib" CFLAGS="-O2 $SECTIONS"
quiet make -j"$JOBS" install

# BUILD: libjpeg-turbo writes the day of the build in itself otherwise.
quiet cmake -S "$B/libjpeg-turbo-$LIBJPEG" -B "$B/libjpeg" -G Ninja -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$P" -DCMAKE_INSTALL_LIBDIR=lib -DENABLE_SHARED=OFF -DWITH_TURBOJPEG=OFF \
    -DWITH_TOOLS=OFF -DWITH_TESTS=OFF -DREQUIRE_SIMD=ON -DBUILD=$LIBJPEG -DCMAKE_C_FLAGS="$SECTIONS"
quiet ninja -C "$B/libjpeg" -j "$JOBS" install

cd "$B/leptonica-$LEPTONICA"
quiet ./configure --prefix="$P" --disable-shared --disable-programs --without-giflib --without-libtiff \
    --without-libwebp --without-libwebpmux --without-libopenjpeg \
    CPPFLAGS="-I$P/include" LDFLAGS="-L$P/lib" CFLAGS="-O2 $SECTIONS"
quiet make -j"$JOBS" install
cd /src

# Leptonica is only static here: the libraries it uses must be linked too.
printf '#!/bin/sh\nexec pkg-config --static "$@"\n' > "$B/pkg-config-static" && chmod +x "$B/pkg-config-static"
# GRAPHICS_DISABLED: no ScrollView, the window for debugging, which starts a Java program.
# TESSERACT_DISABLE_DEBUG_FONTS: the letters for debug pictures, which Leptonica reads from a TIFF:
# without TIFF every start wrote four errors about them.
quiet cmake -S "$B/tesseract-$TESSERACT" -B "$B/tesseract" -G Ninja -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_INSTALL_PREFIX="$P" -DBUILD_SHARED_LIBS=OFF -DPKG_CONFIG_EXECUTABLE="$B/pkg-config-static" \
    -DDISABLED_LEGACY_ENGINE=OFF -DOPENMP_BUILD=OFF -DENABLE_NATIVE=OFF -DBUILD_TRAINING_TOOLS=OFF \
    -DBUILD_TESTS=OFF -DGRAPHICS_DISABLED=ON -DDISABLE_TIFF=ON -DDISABLE_ARCHIVE=ON -DDISABLE_CURL=ON \
    -DINSTALL_CONFIGS=OFF -DENABLE_CCACHE=OFF -DENABLE_PRECOMPILED_HEADERS=OFF \
    -DCMAKE_SKIP_RPATH=ON -DCMAKE_POSITION_INDEPENDENT_CODE=ON -DCMAKE_CXX_FLAGS="$SECTIONS -DTESSERACT_DISABLE_DEBUG_FONTS" \
    -DCMAKE_EXE_LINKER_FLAGS="-static-libstdc++ -static-libgcc -Wl,--gc-sections -Wl,--as-needed -Wl,-z,relro,-z,now"
cp "$B/step.log" "$B/cmake.log"
for want in "HAVE_AVX2: 1" "HAVE_AVX512VNNI: 1" "HAVE_FMA: 1" "HAVE_SSE4_1: 1" "\[DISABLED_LEGACY_ENGINE\]: OFF" "\[OPENMP_BUILD\]: OFF"; do
    grep -qE -- "$want" "$B/cmake.log" || { echo "Tesseract is not configured with $want" >&2; cat "$B/cmake.log" >&2; exit 1; }
done
quiet ninja -C "$B/tesseract" -j "$JOBS" tesseract

OUT=$B/out
mkdir "$OUT"
ENGINE=$OUT/tesseract
cp "$B/tesseract/bin/tesseract" "$ENGINE"
if nm "$ENGINE" | grep -w l_byteaInitFromStream; then
    echo "The program has Leptonica's l_byteaInitFromStream (CVE-2026-137063)" >&2
    exit 1
fi
strip --strip-unneeded "$ENGINE"
cp "$B/tesseract-$TESSERACT/tessdata/pdf.ttf" "$B/osd.traineddata" "$OUT/"

echo "== newest glibc asked: $(objdump -T "$ENGINE" | grep -o 'GLIBC_[0-9.]*' | sort -uV | tail -1)"
needed=$(readelf -d "$ENGINE" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | sort | tr '\n' ' ')
echo "== needed: $needed"
# glibc only.
for lib in $needed; do
    case $lib in libc.so.6 | libm.so.6 | ld-linux-x86-64.so.2) ;; *) echo "$lib is not glibc's" >&2; exit 1 ;; esac
done
# No folder of this container to look for libraries in.
! readelf -d "$ENGINE" | grep -E 'RPATH|RUNPATH' || exit 1
"$ENGINE" --version
# The legacy engine is there, and osd.traineddata is found with --tessdata-dir.
"$ENGINE" --help-extra > "$B/help.txt"
grep -q tesseract_only "$B/help.txt" || { echo "no legacy engine in the program" >&2; exit 1; }
"$ENGINE" --tessdata-dir "$OUT" --list-langs > "$B/langs.txt"
grep -qx osd "$B/langs.txt" || { echo "osd.traineddata is not found" >&2; exit 1; }

# Licences, in one flat file (component::untar keeps plain files only, no folders).
bar=$(printf '=%.0s' {1..78})
part() { printf '\n%s\n%s\n%s\n\n' "$bar" "$1" "$bar"; }
{
    echo "Tesseract $TESSERACT for EyeCanSee"
    echo "$bar"
    echo
    echo "The program tesseract, built by EyeCanSee's tools/build-tesseract-linux.sh"
    echo "(https://github.com/IoSonoPiero/eyecansee) from the unchanged sources of the projects below,"
    echo "all linked inside it. pdf.ttf is Tesseract's. osd.traineddata is the file of"
    echo "https://github.com/tesseract-ocr/tessdata_fast at commit"
    echo "$TESSDATA_FAST, under the same licence as Tesseract."
    part "Tesseract $TESSERACT, and osd.traineddata: Apache License 2.0
https://github.com/tesseract-ocr/tesseract/archive/refs/tags/$TESSERACT.tar.gz"
    cat "$B/tesseract-$TESSERACT/LICENSE"
    printf '\n--- AUTHORS\n\n'
    cat "$B/tesseract-$TESSERACT/AUTHORS"
    part "Leptonica $LEPTONICA
https://github.com/DanBloomberg/leptonica/releases/tag/$LEPTONICA"
    cat "$B/leptonica-$LEPTONICA/leptonica-license.txt"
    part "libjpeg-turbo $LIBJPEG
https://github.com/libjpeg-turbo/libjpeg-turbo/releases/tag/$LIBJPEG
This software is based in part on the work of the Independent JPEG Group."
    cat "$B/libjpeg-turbo-$LIBJPEG/LICENSE.md"
    printf '\n--- README.ijg\n\n'
    cat "$B/libjpeg-turbo-$LIBJPEG/README.ijg"
    part "libpng $LIBPNG
https://download.sourceforge.net/libpng/libpng-$LIBPNG.tar.gz"
    cat "$B/libpng-$LIBPNG/LICENSE"
    part "zlib $ZLIB
https://github.com/madler/zlib/releases/tag/v$ZLIB"
    cat "$B/zlib-$ZLIB/LICENSE"
    part "libstdc++ and libgcc of GCC (Ubuntu 22.04's package), with the GCC Runtime Library Exception"
    cat /usr/share/doc/gcc-11-base/copyright
    printf '\n--- /usr/share/common-licenses/GPL-3\n\n'
    cat /usr/share/common-licenses/GPL-3
} > "$OUT/LICENSES-TESSERACT.txt"

tar -C "$OUT" --owner=0 --group=0 --sort=name --mtime=@0 -cf - . | gzip -n -9 > "/target/tesseract-linux/$NAME"
# What component.rs reads back: every entry a plain file at the top, names under 100 bytes.
tar -tzf "/target/tesseract-linux/$NAME"
ls -la "$OUT"
size=$(stat -c %s "/target/tesseract-linux/$NAME")
sha=$(sha256sum "/target/tesseract-linux/$NAME" | cut -d' ' -f1)
echo "== for src/component.rs"
echo "    version: \"$TESSERACT-$BUILD\","
echo "    file: \"tesseract\","
echo "    url: \"https://github.com/IoSonoPiero/eyecansee/releases/download/components/$NAME\","
echo "    archive: true,"
echo "    sha256: \"$sha\","
echo "    size: $(rev <<<"$size" | sed 's/[0-9]\{3\}/&_/g; s/_$//' | rev),"
