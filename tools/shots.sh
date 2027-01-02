#!/usr/bin/env bash
# Takes again the pictures of the illustrated guide, docs/help/img/<name>.webp: all the scenes of
# tools/shots/, or those named (tools/shots.sh start editor). EyeCanSee, built with the feature
# `shots`, plays each scene (src/shots.rs) and saves the pictures itself.
#
# Where: a desktop session with the screen on and not locked (Wayland sends no frames to a window
# not shown: the picture would come out empty); the window opens on the screen for each scene.
# What it needs: unshare, jq, ffmpeg (stage.sh makes a video with chapters), Ghostscript (`gs`: stage.sh
# makes a PDF with text), and the test files of
# the private notes (notes/test-files; another folder with EYECANSEE_SHOTS_FILES), of which it
# copies only the freely licensed ones listed in
# tools/shots/SOURCES.txt. notes/test-files is the developer's private collection: the public zips of
# the `test-files` release hold other files, so the pictures are taken by the developer.
#
# Isolation, as for the announcement video: a user, mount and network namespace with an empty home
# (/home/demo) made for the pictures, settings in it (dark theme, no update check), the language asked for (see below), made-up
# servers (example.com), a made-up USB stick and external disk (/run/media/demo), and the real disks
# hidden (/sys/class/block, /dev/disk/by-label, /run/media, /mnt, gvfs), as the real USB devices
# but in the scenes of a phone. Nothing of the user's settings, cache or disks is read or written.
#
# The site's pictures (site/img, docs/screenshots) have their scenes in tools/shots/site/, left out
# when no scene is named: tools/shots.sh site/guide site/guide-search site/bookmarks
# site/open-location site/servers, with EYECANSEE_SHOTS_TO=<folder> for the pictures, asked for by
# every scene in a folder (docs/help/img has the guide's, some with the same names). site/grid, site/viewer, site/devices, site/video-convert, site/convert, site/rotate,
# site/model-3d and site/cad-drawing are those of the README and of its pages in docs/ too, site/pdf
# only of the metainfo (docs/screenshots/<name>.png, the first command below only); devices wants a
# real phone, listed and not opened (docs/screenshots/SOURCES.txt), and the FTP server below.
# The tips at startup (src/tips.rs) have their own pictures, docs/tips/<name>.webp, from the scenes of
# tools/shots/tips/, also left out when no scene is named: EYECANSEE_SHOTS_TO=docs/tips tools/shots.sh
# tips/welcome tips/help … (all of them: tools/shots/tips/*.txt). Each is 640 x 360, the part of the
# window the tip is about.
#
# Languages: EYECANSEE_SHOTS_LANG=<code> (default en) takes the pictures in that language, into
# <folder>/<code>/ (docs/help/img/it, docs/tips/it); English ones stay in the folder itself. Only the
# pictures that show words need it: the others are the same for every language. In a scene a line
# that starts with `<code>: ` is for that language only (a click where a label is wider); and
# tools/shots/names.<code>.txt, if there, gives the demo home's folders, disks, bookmarks and servers
# their names in that language (`English<TAB>translated`), in the home and in the scenes' paths.
# Each is the whole window, 1200 x 800 (for those of 0.76.0 src/shots.rs wrote a lossless WebP,
# `encode_lossless()` in place of `encode(QUALITY)`, changed for that run only); then, with
# ImageMagick, for site/img/<name>.png and .webp and docs/screenshots/<name>.webp:
#   magick <name>.webp -strip <name>.png
#   magick <name>.png -resize x533 -strip -quality 82 -define webp:method=6 site/img/<name>.webp
#   magick <name>.png -strip -quality 82 -define webp:method=6 docs/screenshots/<name>.webp
# (docs/screenshots/servers.png stays a PNG, as docs/servers.md shows it: the first command only.)
#
# The pdf scenes (pdf, ocr, tips/pdf, site/pdf) need the PDF engine, EYECANSEE_PDF_ENGINE=<its program>, outside
# /home (the namespace replaces it): for example a copy of the add-on's folder in /tmp. The others
# without it, so that they show it as an add-on not downloaded yet.
#
# A scene with lines `ocr-language fast|best <code>` has those languages of the text recognition as
# if downloaded (empty files: the windows list them, nothing can be read with them).
#
# A scene with the line `ftp-server` has a real FTP server behind the made-up "Home NAS"
# (nas.example.com, user demo, the 13 photos in Photos), started in the namespace for that scene
# only: it needs pyftpdlib, taken from the Python of EYECANSEE_SHOTS_PYTHON (default python3), for
# example from a venv made for it:
#   python3 -m venv /tmp/shots-ftp && /tmp/shots-ftp/bin/pip install pyftpdlib
#   EYECANSEE_SHOTS_TO=<folder> EYECANSEE_SHOTS_PYTHON=/tmp/shots-ftp/bin/python tools/shots.sh site/devices
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)

if [[ ${1:-} == --inside ]]; then
    # In the namespace: $2 = work folder (outside /home), then the scenes.
    WORK=$2; shift 2
    ip link set lo up 2>/dev/null || true
    mount --bind "$WORK/home" /home
    # Of the made-up servers only nas.example.com has an address, for the FTP server of `ftp-server`.
    printf '127.0.0.1 localhost nas.example.com\n' > "$WORK/hosts"
    mount --bind "$WORK/hosts" /etc/hosts
    # The block devices of this computer, before they are hidden: the made-up disks take names
    # none of them has, and its memory cards are told as built in (below).
    real=" $(ls /sys/class/block | tr '\n' ' ')"
    for d in /sys/class/block /dev/disk/by-label /run/media /mnt "/run/user/$SHOTS_UID/gvfs"; do
        if [[ -d $d ]]; then mount -t tmpfs tmpfs "$d"; fi
    done
    # A card of this computer still mounted (in /proc/self/mounts, see below): "MMC", the kind of
    # a memory built in, which the app does not list.
    for d in $real; do
        if [[ $d =~ ^mmcblk[0-9]+$ ]]; then mkdir -p "/sys/class/block/$d/device" && echo MMC > "/sys/class/block/$d/device/type"; fi
    done
    # A USB stick and an external disk, made up: a tmpfs mounted from /dev/sdX1, with a
    # /sys/class/block/sdX1 that leads to a path with "/usb" in it, is what the app takes for an
    # external disk (devices.rs, is_external); the name is that of the mount point. Never the
    # name of a disk of this computer: its stick mounted from that /dev/sdX1 took the place of the
    # made-up one.
    devs=(); for l in {z..f}; do [[ $real == *" sd$l "* ]] || devs+=("sd${l}1"); done; n=0
    for dir in "$WORK"/disks/*/; do
        dev=${devs[n]}; n=$((n + 1)); label=$(basename "$dir")
        mkdir -p "/sys/class/block/devices/usb1/1-1/$dev" "/run/media/demo/$label"
        ln -s "devices/usb1/1-1/$dev" "/sys/class/block/$dev"
        mount -t tmpfs "/dev/$dev" "/run/media/demo/$label"
        # With their dates (stage.sh): a plain copy would date the files today.
        cp -r --preserve=timestamps "$WORK/disks/$label/." "/run/media/demo/$label/"
    done
    # Before any scene: the disks the app takes for external are the made-up ones only. The
    # mounts of this computer stay in /proc/self/mounts under the tmpfs that hides them, and the
    # app goes through that list (devices.rs, external_disks): a stick of this computer mounted
    # from the same /dev/sdX1 as a made-up disk showed with its own name, and the made-up one
    # went (one disk per device); a memory card with no kind in /sys showed as a card.
    external() {  # as devices.rs, external_in
        local dev=$1
        if [[ $dev =~ ^(mmcblk[0-9]+) ]]; then
            [[ $(cat "/sys/class/block/${BASH_REMATCH[1]}/device/type" 2>/dev/null || echo SD) != MMC ]]
            return
        fi
        [[ $(readlink -f "/sys/class/block/$dev" 2>/dev/null) == */usb* ]]
    }
    seen=" "
    while read -r dev mnt _; do
        [[ $dev == /dev/* ]] || continue
        dev=${dev#/dev/}
        external "$dev" || continue
        [[ $seen == *" $dev "* ]] && continue
        seen+="$dev "
        if [[ $mnt != /run/media/demo/* ]]; then
            echo "a disk of this computer would show in the pictures: /dev/$dev on $mnt" >&2
            exit 1
        fi
    done < /proc/self/mounts
    for scene in "$@"; do
        name=$(basename "$scene" .txt)
        # The real USB devices (a phone connected to the computer) stay out of the pictures, but
        # in the scenes of a phone (`phone-folders`): their list in /sys hidden.
        usb=/sys/bus/usb/devices
        if grep -q '^phone-folders ' "$scene"; then
            if mountpoint -q "$usb"; then umount "$usb"; fi
        elif ! mountpoint -q "$usb"; then
            mount -t tmpfs tmpfs "$usb"
        fi
        conf=/home/demo/.config/eyecansee
        rm -rf "$conf" && mkdir -p "$conf"
        # Settings: the common ones, the demo bookmarks with the line `bookmarks` (stage.sh), then
        # the scene's `set <key> <json>` lines.
        settings=$(cat "$WORK/settings.json")
        if grep -q '^bookmarks' "$scene"; then
            settings=$(jq -c --slurpfile b "$WORK/bookmarks.json" '.bookmarks = $b[0]' <<<"$settings")
        fi
        while read -r _ key value; do
            settings=$(jq -c --arg k "$key" --argjson v "$value" '.[$k] = $v' <<<"$settings")
        done < <(grep -E '^set ' "$scene" || true)
        echo "$settings" > "$conf/settings.json"
        install -m 600 "$WORK/servers.json" "$conf/servers.json"
        # `desktop-file`: the applications menu of the demo home starts this EyeCanSee, as a
        # package's does (the box of the PDF documents is there only then); `data-file <path>`: an
        # empty file in ~/.local/share, an add-on taken as downloaded.
        share=/home/demo/.local/share
        rm -rf "$share/applications" "$share/eyecansee" "${conf%/*}/mimeapps.list"
        if grep -q '^desktop-file' "$scene"; then
            mkdir -p "$share/applications"
            printf '[Desktop Entry]\nType=Application\nName=EyeCanSee\nExec=%s %%f\n' "$WORK/eyecansee" > "$share/applications/eyecansee.desktop"
        fi
        while read -r _ file; do
            mkdir -p "$(dirname "$share/$file")" && : > "$share/$file"
        done < <(grep -E '^data-file ' "$scene" || true)
        # `ocr-language fast|best <code>`: a language of the text recognition taken as downloaded, an
        # empty file with its line of the program's list next to it ($WORK/ocr-languages.txt).
        while read -r _ quality code; do
            lang=$share/eyecansee/components/tessdata/$quality/$code
            mkdir -p "${lang%/*}" && : > "$lang.traineddata"
            grep " $code\.$quality\.traineddata " "$WORK/ocr-languages.txt" | tr -d '\n' > "$lang.txt"
        done < <(grep -E '^ocr-language ' "$scene" || true)
        ftp=
        if grep -q '^ftp-server' "$scene"; then
            # The saved FTP server with its password, so that it opens without asking.
            jq '(.[] | select(.scheme == "ftp")).password = "demo"' "$WORK/servers.json" > "$conf/servers.json"
            "${EYECANSEE_SHOTS_PYTHON:-python3}" -m pyftpdlib -i 127.0.0.1 -p 21 -d "$WORK/ftp" -u demo -P demo \
                2>"$WORK/log/$name-ftp.log" &
            ftp=$!
            sleep 1
        fi
        open=$(sed -n 's/^open  *//p' "$scene" | head -1)
        echo "$name: ${open:-/home/demo/Pictures}" >&2
        (cd /home/demo && env HOME=/home/demo XDG_CONFIG_HOME=/home/demo/.config XDG_CACHE_HOME=/home/demo/.cache \
            XDG_DATA_HOME=/home/demo/.local/share EYECANSEE_LANG="$SHOTS_LANG" EYECANSEE_LOG="$WORK/log/$name.log" \
            EYECANSEE_SHOTS_SCENE="$scene" EYECANSEE_SHOTS_OUT="$WORK/out" \
            timeout 180 "$WORK/eyecansee" "${open:-/home/demo/Pictures}") || echo "$name: exit $?" >&2
        if [[ -n $ftp ]]; then kill "$ftp"; wait "$ftp" 2>/dev/null || true; fi
    done
    exit 0
fi

FILES=${EYECANSEE_SHOTS_FILES:-$ROOT/notes/test-files}
LANGUAGE=${EYECANSEE_SHOTS_LANG:-en}
[[ $LANGUAGE =~ ^[a-z]{2}$ ]] || { echo "EYECANSEE_SHOTS_LANG: a language code, as en or it" >&2; exit 1; }
NAMES=$ROOT/tools/shots/names.$LANGUAGE.txt
TARGET=${CARGO_TARGET_DIR:-$ROOT/target}
SCENES=()
for n in "${@:-}"; do
    [[ -z $n ]] && continue
    [[ -f $ROOT/tools/shots/$n.txt ]] || { echo "no scene tools/shots/$n.txt" >&2; exit 1; }
    SCENES+=("$n")
done
if (( ${#SCENES[@]} == 0 )); then
    for f in "$ROOT"/tools/shots/*.txt; do
        [[ $(basename "$f") == SOURCES.txt ]] || SCENES+=("$(basename "$f" .txt)")
    done
fi
# The pictures have the name of the scene without its folder: `site/pdf` would be written over the
# guide's `pdf`, and two of the same name in one run one over the other.
declare -A TAKEN=()
for n in "${SCENES[@]}"; do
    if [[ $n == */* && -z ${EYECANSEE_SHOTS_TO:-} ]]; then
        echo "$n: say where its pictures go with EYECANSEE_SHOTS_TO=<folder>" >&2; exit 1
    fi
    if [[ -n ${TAKEN[${n##*/}]:-} ]]; then
        echo "$n and ${TAKEN[${n##*/}]} have pictures of the same name: one run each" >&2; exit 1
    fi
    TAKEN[${n##*/}]=$n
done
[[ -d $FILES/foto-video ]] || { echo "test files not found in $FILES (EYECANSEE_SHOTS_FILES)" >&2; exit 1; }
for n in "${SCENES[@]}"; do
    if grep -q '^ftp-server' "$ROOT/tools/shots/$n.txt" && ! "${EYECANSEE_SHOTS_PYTHON:-python3}" -c 'import pyftpdlib' 2>/dev/null; then
        echo "$n needs pyftpdlib: see the top of this script (EYECANSEE_SHOTS_PYTHON)" >&2; exit 1
    fi
done
if [[ $(gdbus call --session --dest org.gnome.ScreenSaver --object-path /org/gnome/ScreenSaver \
        --method org.gnome.ScreenSaver.GetActive 2>/dev/null) == "(true,)" ]]; then
    echo "the screen is locked or off: the pictures would come out empty" >&2; exit 1
fi

# EYECANSEE_SHOTS_NOBUILD=1: already built (in $TARGET), for example through a queue of builds.
[[ -n ${EYECANSEE_SHOTS_NOBUILD:-} ]] || (cd "$ROOT" && cargo build --release --features shots)
# Outside /home, which the namespace replaces with the demo home.
WORK=$(mktemp -d "${TMPDIR:-/tmp}/eyecansee-shots.XXXXXX")
[[ $WORK != /home/* ]] || { echo "TMPDIR must be outside /home" >&2; exit 1; }
# EYECANSEE_SHOTS_KEEP=1 keeps it, with the logs of each scene in log/.
[[ -n ${EYECANSEE_SHOTS_KEEP:-} ]] && echo "work folder: $WORK" >&2 || trap 'rm -rf "$WORK"' EXIT
cp "$TARGET/release/eyecansee" "$WORK/"
cp "$ROOT/src/ocr_langs/included.txt" "$WORK/ocr-languages.txt"
mkdir -p "$WORK/scenes" "$WORK/out" "$WORK/log"
# The scene as this language plays it: its own lines (`it: …`) kept without the mark, those of the
# other languages dropped, the folders of the demo home in the paths by their names in the language.
RENAME=()
if [[ -f $NAMES ]]; then
    while IFS=$'\t' read -r en own; do
        if [[ -n $en && -n $own ]]; then RENAME+=(-e "s,/$en(/|\$),/$own\\1,g"); fi
    done < "$NAMES"
fi
PATHS=()
for n in "${SCENES[@]}"; do
    mkdir -p "$(dirname "$WORK/scenes/$n.txt")"
    # A scene that names no folder starts in Pictures, by its name in the language.
    { cat "$ROOT/tools/shots/$n.txt"; grep -q '^open ' "$ROOT/tools/shots/$n.txt" || echo "open /home/demo/Pictures"; } \
        | sed -E -e "s/^$LANGUAGE: *//" -e '/^[a-z][a-z]: /d' "${RENAME[@]}" > "$WORK/scenes/$n.txt"
    PATHS+=("$WORK/scenes/$n.txt")
done
"$ROOT/tools/shots/stage.sh" "$FILES" "$WORK" "$NAMES"

# Kept on while the pictures are taken: a screen gone dark sends no frames.
INHIBIT=()
command -v gnome-session-inhibit >/dev/null && INHIBIT=(gnome-session-inhibit --inhibit idle --reason "EyeCanSee screenshots")
"${INHIBIT[@]}" env SHOTS_UID="$(id -u)" SHOTS_LANG="$LANGUAGE" unshare -r -n -m --propagation private \
    "$0" --inside "$WORK" "${PATHS[@]}"

TO=${EYECANSEE_SHOTS_TO:-$ROOT/docs/help/img}
[[ $LANGUAGE == en ]] || TO=$TO/$LANGUAGE
mkdir -p "$TO"
missing=0
for n in "${SCENES[@]}"; do
    # A scene can save more pictures than its own (crops): every `shot <name>`.
    for pic in $(awk '$2 == "shot" { print ($3 ~ /^[a-z]/ ? $3 : FILENAME) }' "$WORK/scenes/$n.txt" | sed 's|.*/||; s|\.txt$||' | sort -u); do
        if [[ -f $WORK/out/$pic.webp ]]; then
            cp "$WORK/out/$pic.webp" "$TO/"
            echo "$pic.webp $(stat -c %s "$WORK/out/$pic.webp") B"
        else
            echo "$pic.webp: NOT TAKEN (log: $(tail -3 "$WORK/log/$n.log" 2>/dev/null | tr '\n' ' '))" >&2
            missing=1
        fi
    done
done
"$ROOT/tools/check-sizes.sh"
exit $missing
