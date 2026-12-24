#!/bin/bash
# The CAD engine, downloaded by EyeCanSee the first time a STEP, IGES or BREP file is opened
# (src/occt.rs, src/component.rs): Open CASCADE Technology built from its official sources,
# only the toolkits for reading STEP and IGES with colours and assemblies (XCAF) and for turning
# surfaces into triangles, linked statically with our program (tools/occt/ecs_occt_main.cpp and
# ecs_occt.cpp) into one executable, eyecansee-occt-engine, that EyeCanSee starts for each model
# (#175; up to 8.0.2-1 it was a library, libecs_occt.so). Built in the AppImage's container
# (Ubuntu 22.04, glibc 2.35), with libstdc++ inside, so that it runs on older distributions too.
# JOBS=<n> builds with n jobs instead of one for each processor.
# Output: target/occt-linux/occt-linux-x64-<version>-<build>.tar.gz (the engine, licences, source).
set -euo pipefail
# From the repository's folder wherever it is started: podman mounts it (audit 7.6).
cd "$(dirname "$0")/.."
OCCT=8.0.2 TAG=V8_0_2 BUILD=3
# SHA-256 of the tag's archive (tools/fetch.sh), the same as in build-occt-windows.ps1. OCCT publishes
# no hash of its sources; the commit inside the archive is the tag's. To update: the new one here.
OCCT_SHA256=4b3ecaa559cd4f772a8a763668ca692bf79a36b05c41e8871139eb8d4625de9c

if [[ ! -f /.dockerenv && ! -f /run/.containerenv ]]; then
    mkdir -p target/occt-linux
    exec podman run --rm -e JOBS -v "$PWD":/src:z -v "${APPIMAGE_CACHE:-eyecansee-appimage-cache}":/cache -w /src \
        docker.io/library/ubuntu:22.04 bash tools/build-occt-linux.sh
fi

export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq build-essential cmake ninja-build curl ca-certificates >/dev/null
source tools/fetch.sh

B=$(mktemp -d -p /cache)
# The build folder goes also when the script stops halfway (audit 7.6).
trap 'rm -rf "$B"' EXIT
P=$B/prefix
fetch "https://github.com/Open-Cascade-SAS/OCCT/archive/refs/tags/$TAG.tar.gz" $OCCT_SHA256 "$B/occt.tar.gz"
tar xzf "$B/occt.tar.gz" -C "$B"
SRC=$(echo "$B"/OCCT-*)

# Only what reading needs: no drawing (OpenGL, FreeType, X11, Tk), no other formats' libraries.
cmake -S "$SRC" -B "$B/build" -G Ninja -DCMAKE_BUILD_TYPE=Release -DBUILD_LIBRARY_TYPE=Static \
    -DCMAKE_POSITION_INDEPENDENT_CODE=ON -DCMAKE_CXX_FLAGS="-ffunction-sections -fdata-sections -fvisibility=hidden -fvisibility-inlines-hidden" \
    -DINSTALL_DIR="$P" -DBUILD_MODULE_FoundationClasses=ON -DBUILD_MODULE_ModelingData=ON \
    -DBUILD_MODULE_ModelingAlgorithms=ON -DBUILD_MODULE_DataExchange=OFF -DBUILD_MODULE_Visualization=OFF \
    -DBUILD_MODULE_ApplicationFramework=OFF -DBUILD_MODULE_Draw=OFF \
    -DBUILD_ADDITIONAL_TOOLKITS="TKDE TKXSBase TKDESTEP TKDEIGES TKXCAF TKRWMesh TKService TKV3d TKVCAF TKCDF TKLCAF TKCAF" \
    -DUSE_FREETYPE=OFF -DUSE_XLIB=OFF -DUSE_OPENGL=OFF -DUSE_GLES2=OFF -DUSE_TK=OFF -DUSE_FREEIMAGE=OFF \
    -DUSE_RAPIDJSON=OFF -DUSE_DRACO=OFF -DUSE_TBB=OFF -DUSE_VTK=OFF -DUSE_FFMPEG=OFF -DUSE_OPENVR=OFF \
    -DBUILD_DOC_Overview=OFF > "$B/cmake.log" || { tail -30 "$B/cmake.log"; exit 1; }
ninja -C "$B/build" -j "${JOBS:-$(nproc)}" install > "$B/build.log" || { tail -40 "$B/build.log"; exit 1; }

OUT=$B/out
mkdir -p "$OUT"
ENGINE=$OUT/eyecansee-occt-engine
# ecs_occt_main.cpp includes ecs_occt.cpp: one file to compile. --wrap: memory that runs out ends
# the engine there (`no_memory`).
g++ -std=c++17 -O2 -fvisibility=hidden -fvisibility-inlines-hidden -ffunction-sections -fdata-sections \
    -I"$P/include/opencascade" tools/occt/ecs_occt_main.cpp \
    -Wl,--start-group "$P"/lib/*.a -Wl,--end-group -Wl,--gc-sections -Wl,--as-needed \
    -Wl,--wrap=malloc,--wrap=calloc,--wrap=realloc,--wrap=posix_memalign \
    -static-libstdc++ -static-libgcc -lpthread -ldl -o "$ENGINE"
strip --strip-unneeded "$ENGINE"
echo "== needed"
readelf -d "$ENGINE" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p' | tr '\n' ' '
echo
# Started without a file it must still say who it is, then why not, and stop with 2.
SAID=$("$ENGINE" | tr '\n' '|') && CODE=0 || CODE=$?
[[ $CODE == 2 && "$SAID" == "eyecansee-occt-engine 1|error "* ]] || { echo "the engine said ($CODE): $SAID"; exit 1; }
echo "== the engine answers: $SAID"
cp "$SRC/LICENSE_LGPL_21.txt" "$OUT/LICENSE.occt-LGPL-2.1"
cp "$SRC/OCCT_LGPL_EXCEPTION.txt" "$OUT/LICENSE.occt-exception"
cat > "$OUT/SOURCE.txt" <<EOF
Open CASCADE Technology $OCCT, built by EyeCanSee's tools/build-occt-linux.sh from
https://github.com/Open-Cascade-SAS/OCCT/archive/refs/tags/$TAG.tar.gz
with ecs_occt_main.cpp, ecs_occt.cpp and ecs_step_pieces.hpp of tools/occt (https://github.com/IoSonoPiero/eyecansee).
EOF
NAME=occt-linux-x64-$OCCT-$BUILD.tar.gz
tar -C "$OUT" --owner=0 --group=0 --sort=name --mtime=@0 -czf "/src/target/occt-linux/$NAME" .
ls -la "$OUT" "/src/target/occt-linux/$NAME"
sha256sum "/src/target/occt-linux/$NAME"
