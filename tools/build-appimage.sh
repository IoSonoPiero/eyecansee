#!/usr/bin/env bash
# Builds EyeCanSee-<version>-x86_64.AppImage in an Ubuntu 22.04 container (podman), so that it runs on
# distributions with glibc 2.35 or newer. libheif is compiled into the executable (embedded-libheif);
# its decoders (libde265 for HEIC, dav1d for AVIF) are built from source at the versions below (Ubuntu's
# are years old) and shipped inside the AppImage. ImageMagick 7 (rare formats; Ubuntu 22.04 only has 6) is
# built from source too, with its coders inside the library; the format libraries it uses come from Ubuntu.
# LICENSE and THIRD-PARTY-LICENSES.txt go in usr/share/doc/eyecansee/ inside the AppImage.
# Usage: tools/build-appimage.sh   (output in target/appimage/)
#        tools/build-appimage.sh --check   (clippy, also with the shots and rpm features and without pdf
#                                           and print, and the tests
#                                           with the same libraries plus libmpv and FFmpeg for the video
#                                           tests, no AppImage; used by ci.yml)
#        tools/build-appimage.sh --fast    (profile `release`: AppImage for tests, the end of the build
#                                           uses every core; releases always use `dist`)
# The cache (rustup, cargo, decoders, ImageMagick) is the podman volume eyecansee-appimage-cache, or the
# folder in APPIMAGE_CACHE (used by GitHub Actions, which saves it between runs).
set -euo pipefail
cd "$(dirname "$0")/.."

if [[ "${1:-}" != "--inside" ]]; then
    # CI (set by GitHub) passed in: the tests' waits are longer there (src/test_wait.rs).
    podman run --rm -e CI -v "$PWD":/src:z -v "${APPIMAGE_CACHE:-eyecansee-appimage-cache}":/cache -w /src \
        docker.io/library/ubuntu:22.04 bash tools/build-appimage.sh --inside "$@"
    exit
fi

export DEBIAN_FRONTEND=noninteractive CARGO_HOME=/cache/cargo RUSTUP_HOME=/cache/rustup
export CARGO_TARGET_DIR=/src/target/appimage PATH=/cache/cargo/bin:$PATH
# Ubuntu's archive is sometimes in the middle of a sync (index of the wrong size, packages that
# give 404): the CI fell twice on 9/12/2026. Up to three tries, a minute apart, each with a fresh
# index.
apt_try() {
    for try in 1 2 3; do
        apt-get update -qq && apt-get "$@" && return 0
        [ "$try" = 3 ] || { echo "apt-get failed (try $try of 3): again in 60 s" >&2; sleep 60; }
    done
    return 1
}
apt_try install -y -qq build-essential cmake nasm curl file jq pkg-config meson ninja-build \
    libglib2.0-0 libclang-dev libpng-dev libjpeg-turbo8-dev libtiff-dev libwebp-dev libopenjp2-7-dev \
    liblcms2-dev libfreetype-dev libbz2-dev liblzma-dev zlib1g-dev libxkbcommon-x11-0 >/dev/null
source tools/fetch.sh
DE265=1.1.3 DAV1D=1.5.5
# SHA-256 of the sources (tools/fetch.sh). To update a version: its new SHA-256 here, checked against
# what the project publishes. libde265: the tag's archive, as in the Flatpak manifest; GitHub publishes
# no hash for it, its content is the same as the release's libde265-1.1.3.tar.gz (whose SHA-256 GitHub
# shows). dav1d: VideoLAN's release tarball, with its published .sha256 and signature.
DE265_URL=https://github.com/strukturag/libde265/archive/refs/tags/v$DE265.tar.gz
DE265_SHA256=189baa08fd6d2dd34db099de411bd6b2e6bd5eb88e81236a3d0fa3826b9715c4
DAV1D_URL=https://downloads.videolan.org/pub/videolan/dav1d/$DAV1D/dav1d-$DAV1D.tar.xz
DAV1D_SHA256=ca96b1d0ba3f01f55de7231d775892b64994ba061aaeeaaa4f662a390b3abf9e
DEPS=/cache/deps-de265-$DE265-dav1d-$DAV1D
# The build folders go when the script ends, also when it stops halfway (audit 7.6).
B=
trap 'rm -rf "$B"' EXIT
# A folder is complete when the last file each block writes is there (COPYING.dav1d, then
# COPYING.ImageMagick): one left halfway by a stopped build is made again, not taken as good.
[[ -f $DEPS/COPYING.dav1d ]] || rm -rf "$DEPS"
if [[ ! -d $DEPS ]]; then
    B=$(mktemp -d -p /cache)  # not /tmp: meson copies its per-container SELinux label
    fetch $DE265_URL $DE265_SHA256 "$B/libde265.tar.gz"
    tar xzf "$B/libde265.tar.gz" -C "$B"
    cmake -S "$B/libde265-$DE265" -B "$B/de265" -DCMAKE_BUILD_TYPE=Release -DCMAKE_INSTALL_PREFIX=$DEPS \
        -DCMAKE_INSTALL_LIBDIR=lib -DENABLE_DECODER=OFF -DENABLE_ENCODER=OFF -DENABLE_SDL=OFF
    cmake --build "$B/de265" -j"$(nproc)" --target install
    fetch $DAV1D_URL $DAV1D_SHA256 "$B/dav1d.tar.xz"
    tar xJf "$B/dav1d.tar.xz" -C "$B"
    meson setup "$B/dav1d" "$B/dav1d-$DAV1D" --buildtype=release --prefix=$DEPS --libdir=lib \
        -Denable_tools=false -Denable_tests=false
    ninja -C "$B/dav1d" install
    cp "$B/libde265-$DE265/COPYING" $DEPS/COPYING.libde265
    cp "$B/dav1d-$DAV1D/COPYING" $DEPS/COPYING.dav1d
    rm -rf "$B"; B=
fi
IM=7.1.2-38
# The tag's archive, as in the Flatpak manifest (no published hash; same files as the release's
# ImageMagick-7.1.2-38.tar.xz, whose SHA-256 GitHub shows, plus the repository's own extras).
IM_URL=https://github.com/ImageMagick/ImageMagick/archive/refs/tags/$IM.tar.gz
IM_SHA256=87b7fa4c3190143d77acf1ecf0006f2ac8b492bccbab018f7189ed0cc82e1605
IMDIR=/cache/imagemagick-$IM
[[ -f $IMDIR/COPYING.ImageMagick ]] || rm -rf "$IMDIR"
if [[ ! -d $IMDIR ]]; then
    B=$(mktemp -d -p /cache)
    fetch $IM_URL $IM_SHA256 "$B/imagemagick.tar.gz"
    tar xzf "$B/imagemagick.tar.gz" -C "$B"
    (cd "$B/ImageMagick-$IM" && ./configure -q --prefix=$IMDIR --enable-shared --disable-static \
        --without-modules --enable-hdri --without-magick-plus-plus --without-perl --without-x --without-xml --disable-docs \
        && make -s -j"$(nproc)" install)
    cp "$B/ImageMagick-$IM/LICENSE" $IMDIR/COPYING.ImageMagick
    rm -rf "$B"; B=
fi
export PKG_CONFIG_PATH=$DEPS/lib/pkgconfig:$IMDIR/lib/pkgconfig LD_LIBRARY_PATH=$DEPS/lib:$IMDIR/lib
export CMAKE_PREFIX_PATH=$DEPS
# rustup-init of a named rustup release, with the SHA-256 that static.rust-lang.org publishes next to
# it (rustup-init.sha256). Rust itself is the version of rust-toolchain.toml.
RUSTUP=1.29.3 RUSTUP_SHA256=b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55
if [[ ! -x /cache/cargo/bin/cargo ]]; then
    fetch https://static.rust-lang.org/rustup/archive/$RUSTUP/x86_64-unknown-linux-gnu/rustup-init \
        $RUSTUP_SHA256 /cache/rustup-init
    chmod +x /cache/rustup-init
    /cache/rustup-init -y --default-toolchain none
    rm /cache/rustup-init
fi
rustup toolchain install --no-self-update

# `count`: only the packages have the count of the copies in use (src/copy_count.rs, #443); the
# tests of --check are built with it too, but a test build never has its address.
FEATURES=(--no-default-features --features heif,magick,pdf,print,count,libheif-rs/embedded-libheif)
if [[ "${2:-}" == "--check" ]]; then
    # Own target folder: the dev build must not touch the one of the AppImage. The #[ignore] tests
    # (real trash, phone, USB stick, tools) do not run.
    export CARGO_TARGET_DIR=/src/target/appimage-check
    cargo clippy --locked --all-targets "${FEATURES[@]}" -- -D warnings
    # The code behind the features of the guide's pictures (shots) and of the Fedora package (rpm),
    # which no other build of the CI compiles before COPR does at the tag (audit 7.5).
    cargo clippy --locked --all-targets "${FEATURES[@]}" --features shots,rpm -- -D warnings
    # Without the PDF pages (#396), printing (#385) and the count (#443), which every package has:
    # the code without them must still build.
    cargo clippy --locked --all-targets --no-default-features --features heif,magick,libheif-rs/embedded-libheif -- -D warnings
    # The PDF engine (pdf-engine/), a program of its own with its own Cargo.lock, shipped as an
    # add-on: no other build of the CI compiled it (audit 8/12 G.1).
    cargo clippy --locked --all-targets --manifest-path pdf-engine/Cargo.toml -- -D warnings
    # The video player's tests need libmpv and FFmpeg (audit P.2): Ubuntu's, here only, not in the
    # AppImage's build. libmpv 0.34 is the oldest EyeCanSee takes (src/mpv_load.rs, MIN_API), and
    # has H.264 and HEVC, so it is the one the tests load (not the downloaded video engine); it
    # brings libasound, libpulse and libfontconfig. With them a test that skips itself because a
    # tool is missing fails (src/test_skip.rs).
    apt_try install -y -qq --no-install-recommends libmpv1 ffmpeg pulseaudio >/dev/null
    # A sound output, which a container lacks: without one mpv drops a file with sound only, and
    # the tests of a video with sound never see it play. PulseAudio with no card makes a null
    # output that takes the sound at the pace it plays; ALSA's null device takes it all at once
    # (a 5 s sound "played" in 0.3 s, tried in an Ubuntu 22.04 container on 7/12/2026). Its socket
    # takes anyone, named in PULSE_SERVER: the tests run in their own folder
    # (src/audit_family_1/harness.rs) have another XDG_CONFIG_HOME, where the usual cookie is not.
    pulseaudio -D -n --exit-idle-time=-1 -L module-null-sink \
        -L "module-native-protocol-unix auth-anonymous=1 socket=/tmp/eyecansee-pulse"
    export PULSE_SERVER=unix:/tmp/eyecansee-pulse
    # The FFmpeg the program downloads, checked against its SHA-256 in src/component.rs, only for the
    # tests that turn an MKV, which Ubuntu's 4.4 cannot (src/test_skip.rs, run_with_recent_ffmpeg):
    # not in PATH, the other tests keep Ubuntu's.
    EYECANSEE_RECENT_FFMPEG=$(python3 tools/ci-components.py install linux \
        /cache/components-download /cache/components FFMPEG | sed -n 's/^ffmpeg=//p')
    export EYECANSEE_RECENT_FFMPEG
    export EYECANSEE_NO_SKIP=1
    # Each test that skips itself is also written to this file, printed at the end: without
    # --nocapture its "skipped" would be hidden (audit P.2).
    export EYECANSEE_SKIPPED=$CARGO_TARGET_DIR/skipped.txt
    rm -f "$EYECANSEE_SKIPPED"
    r=0
    # With the PDF pages and printing, as the packages; the tests that need the PDF engine are
    # #[ignore].
    cargo test --locked "${FEATURES[@]}" || r=$?
    # The PDF engine's tests; those that need PDFium are #[ignore].
    cargo test --locked --manifest-path pdf-engine/Cargo.toml || r=$?
    if [[ -s $EYECANSEE_SKIPPED ]]; then
        echo "::warning::$(wc -l <"$EYECANSEE_SKIPPED") tests skipped, a tool missing: listed below"
        sort "$EYECANSEE_SKIPPED"
    fi
    exit $r
fi
# Profile `dist` (Cargo.toml): smaller executable, slower build (fat LTO on one core).
PROFILE=dist
[[ "${2:-}" == "--fast" ]] && PROFILE=release
# libheif caches the decoders it found in its CMake build folder: start clean every time.
rm -rf "$CARGO_TARGET_DIR"/$PROFILE/build/libheif-sys-*
cargo build --profile $PROFILE --locked "${FEATURES[@]}"

VER=$(cat VERSION)
APPDIR=$CARGO_TARGET_DIR/AppDir
rm -rf "$APPDIR"
install -Dm644 LICENSE "$APPDIR/usr/share/doc/eyecansee/LICENSE"
install -Dm644 assets/io.github.IoSonoPiero.EyeCanSee.metainfo.xml "$APPDIR/usr/share/metainfo/io.github.IoSonoPiero.EyeCanSee.metainfo.xml"
# ponytail: the appimage.github.io catalog reads only *appdata.xml (its PR #3874 would fix that);
# the link gives our entry its metainfo data. AppImage only, never in the Flatpak or the RPM.
ln -s io.github.IoSonoPiero.EyeCanSee.metainfo.xml "$APPDIR/usr/share/metainfo/io.github.IoSonoPiero.EyeCanSee.appdata.xml"
# linuxdeploy copies the Ubuntu copyright file of every library it bundles, but misses these two
# (it looks for /lib/..., dpkg knows them as /usr/lib/...): their licences go in by hand.
for pkg in liblzma5 libbz2-1.0; do
    install -Dm644 "/usr/share/doc/$pkg/copyright" "$APPDIR/usr/share/doc/$pkg/copyright"
done
LICENSES=$APPDIR/usr/share/doc/eyecansee/THIRD-PARTY-LICENSES.txt
tools/third-party-licenses.sh "$LICENSES" "${FEATURES[@]}"
# A missing licence text stops the build (set -e): the AppImage never ships without it.
for lib in "libde265 $DE265 $DE265_URL $DEPS" "dav1d $DAV1D $DAV1D_URL $DEPS" "ImageMagick $IM $IM_URL $IMDIR"; do
    set -- $lib
    printf '\n%s\n%s %s (shared library in usr/lib)\nSource: %s\n%s\n\n' "$(printf '=%.0s' {1..78})" "$1" "$2" "$3" \
        "$(printf '=%.0s' {1..78})" >> "$LICENSES"
    cat "$4/COPYING.$1" >> "$LICENSES"
done
# linuxdeploy fixed to a named release (with its appimagetool), never "continuous": that one is rebuilt
# almost daily and changed appimagetool under us once. To update: new release name, URL and SHA-256 here.
LD_VERSION=1-alpha-20251107-1
LD_SHA256=c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d
LD=/cache/linuxdeploy-$LD_VERSION-x86_64.AppImage
if ! echo "$LD_SHA256  $LD" | sha256sum -c --quiet 2>/dev/null; then
    curl -sSfL -o "$LD.part" \
        "https://github.com/linuxdeploy/linuxdeploy/releases/download/$LD_VERSION/linuxdeploy-x86_64.AppImage"
    echo "$LD_SHA256  $LD.part" | sha256sum -c --quiet || { echo "linuxdeploy: SHA-256 mismatch"; exit 1; }
    chmod +x "$LD.part" && mv "$LD.part" "$LD"
fi
cd "$CARGO_TARGET_DIR"
# appimagetool (since 31 October 2026) wants a PNG named after Icon= at the top of the AppDir, to make
# .DirIcon from it; linuxdeploy puts the SVG there, so the PNG goes in first.
install -m 644 /src/assets/eyecansee.png "$APPDIR/eyecansee.png"
# winit opens libxkbcommon-x11 at run time (dlopen) on X11, so linuxdeploy does not see it: without it the
# app panics at start on systems that lack it (the AppImage catalog test, Ubuntu 22.04 with Xvfb).
# libxkbcommon itself stays the system's: the 22.04 copy is older than the keyboard files of newer
# systems (Kubuntu 26.04 printed "unrecognized keysym dead_hamza" from its Compose file).
# Update information for AppImageUpdate and the tools built on it (#107): the latest GitHub release's
# .zsync, made next to the AppImage by appimagetool. No GPG signature inside, ever (decided in #107):
# EyeCanSee's own update checks the minisign signature.
export LDAI_UPDATE_INFORMATION="gh-releases-zsync|IoSonoPiero|eyecansee|latest|EyeCanSee-*-x86_64.AppImage.zsync"
APPIMAGE_EXTRACT_AND_RUN=1 LINUXDEPLOY_OUTPUT_VERSION=$VER $LD --appdir "$APPDIR" \
    -e $PROFILE/eyecansee -l /usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so.0 --exclude-library 'libxkbcommon.so*' -d /src/assets/eyecansee.desktop -i /src/assets/eyecansee.svg -i /src/assets/eyecansee.png --output appimage
chown "$(stat -c %u:%g /src)" EyeCanSee-*.AppImage EyeCanSee-*.AppImage.zsync
ls -l EyeCanSee-*.AppImage EyeCanSee-*.AppImage.zsync
