#!/usr/bin/env bash
# Warns (never fails) about files in src/ and its subfolders longer than 800 lines, not counting
# the tests: a file stops at its `#[cfg(test)]` followed by an inline `mod … {` (a `#[cfg(test)]` on
# a single function or on `mod x;` does not end it) (audit 7.3). The files of test-only modules
# (`#[cfg(test)] mod x;`, with their own subfolders) are all tests: they are counted whole, against
# the same limit, with a warning of their own. Also about the pictures built into the program, those
# of the illustrated guide and of the tips at startup with those of each language (docs/help/img,
# docs/tips and their <language>/ folders, *.webp): each under 250 KB, all together under 3.2 MB
# (3 MB until 0.79.0; with the pictures of the print window they are 3.03). On
# GitHub Actions the warning shows up as an annotation on the file.
# Usage: tools/check-sizes.sh [limit]
set -euo pipefail
cd "$(dirname "$0")/.."
LIMIT=${1:-800}
# The files of the modules declared `#[cfg(test)] mod x;` (a `#[path]` in between is followed):
# x.rs or x/mod.rs next to a main.rs or mod.rs, otherwise in the folder named after the file.
test_only=$(find src -name '*.rs' -print0 | xargs -0 awk '
    FNR == 1 { test = 0; path = "" }
    /^[[:space:]]*#\[cfg\(test\)\][[:space:]]*$/ { test = 1; next }
    test && /^[[:space:]]*#\[path = "[^"]+"\]/ { match($0, /"[^"]+"/); path = substr($0, RSTART + 1, RLENGTH - 2); next }
    test && /^[[:space:]]*(pub(\([a-z]+\))? )?mod [a-z_0-9]+;/ {
        name = $0; sub(/.*mod /, "", name); sub(/;.*/, "", name)
        dir = FILENAME; sub(/\/[^\/]*$/, "", dir)
        if (path != "") { print dir "/" path }
        else {
            if (FILENAME !~ /\/(main|mod)\.rs$/) { dir = FILENAME; sub(/\.rs$/, "", dir) }
            print dir "/" name ".rs"; print dir "/" name "/"
        }
    }
    { test = 0; path = "" }')
is_test_only() {
    local t
    while IFS= read -r t; do
        [[ -n $t && ( $1 == "$t" || ( $t == */ && $1 == "$t"* ) ) ]] && return 0
    done <<<"$test_only"
    return 1
}
while IFS= read -r f; do
    if is_test_only "$f"; then
        n=$(wc -l <"$f")
        if (( n > LIMIT )); then
            echo "::warning file=$f::$f has $n lines, all tests (limit $LIMIT): split it by topic"
        fi
        continue
    fi
    n=$(awk '/^[[:space:]]*#\[cfg\(test\)\][[:space:]]*$/ { mark = 1; held++; next }
             mark && /^[[:space:]]*(pub(\([a-z]+\))? )?mod [a-z_0-9]+ *\{/ { held--; exit }
             { mark = 0 }
             { n++ }
             END { print n + held + 0 }' "$f")
    if (( n > LIMIT )); then
        echo "::warning file=$f::$f has $n lines without tests (limit $LIMIT): split it by topic"
    fi
done < <(find src -name '*.rs' | sort)
IMG_LIMIT=$((250 * 1024))
IMG_TOTAL_LIMIT=$((32 * 1024 * 1024 / 10))
total=0
for f in docs/help/img/*.webp docs/help/img/*/*.webp docs/tips/*.webp docs/tips/*/*.webp; do
    [[ -e $f ]] || continue
    n=$(stat -c %s "$f")
    total=$((total + n))
    if (( n > IMG_LIMIT )); then
        echo "::warning file=$f::$f is $n bytes (limit $IMG_LIMIT): a smaller part, width or quality"
    fi
done
if (( total > IMG_TOTAL_LIMIT )); then
    echo "::warning::the pictures of the guide and of the tips are $total bytes together (limit $IMG_TOTAL_LIMIT): the program carries them all"
fi
