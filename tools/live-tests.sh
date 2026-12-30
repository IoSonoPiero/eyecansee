#!/usr/bin/env bash
# The tests on real devices and servers, and those that kill EyeCanSee halfway, run again all the
# same at the start of each cycle. Linux, no sudo. Which tests: the section "Every release, with the
# test phone or the test server" of tools/ignored-tests.md, by the variables each one names there
# (in brackets: not needed). A name, a password or a serial comes only from those variables.
#
#   tools/live-tests.sh                   every group
#   tools/live-tests.sh sftp killed       only these: phone sftp ftp gvfs disks killed
#   CARGO="nice cargo" tools/live-tests.sh
#
# A test that cannot run says "skipped: why", never "passed". The exit code is 1 if one failed.
set -u
cd "$(dirname "$0")/.."
read -ra cargo <<<"${CARGO:-cargo}"
build=(--locked --profile prova --no-default-features --features heif,magick,pdf,print)
declare -A var=([phone]=EYECANSEE_MTP [sftp]=EYECANSEE_SFTP [ftp]=EYECANSEE_FTP [gvfs]='EYECANSEE_GVFS_[A-Z]+' [disks]=EYECANSEE_OTHER_DISK [killed]='killed halfway:')
groups=("$@")
(($#)) || groups=(phone sftp ftp gvfs disks killed)
for g in "${groups[@]}"; do
    [[ -n "${var[$g]:-}" ]] || { echo "No group \"$g\": phone sftp ftp gvfs disks killed"; exit 2; }
done

tmp=$(mktemp -d)
# Never the real settings, thumbnails and trash.
export XDG_CONFIG_HOME="$tmp/config" XDG_CACHE_HOME="$tmp/cache" XDG_DATA_HOME="$tmp/data" EYECANSEE_MULTI=1
"${cargo[@]}" test "${build[@]}" --no-run -q || { echo "Build failed"; exit 1; }
"${cargo[@]}" test "${build[@]}" -q -- --list 2>/dev/null | sed -n 's/: test$//p' >"$tmp/tests"

passed=() failed=() skipped=()

# Why the test of the line $2 cannot run in the group $1, if it cannot.
missing() {
    local need v
    need=$(sed 's/\[[^]]*\]//g' <<<"$2" | grep -oE 'EYECANSEE_[A-Z_]+|[A-Z][A-Z0-9_]+(=<)' | tr -d '=<' | sort -u)
    # In place of ~/.ssh, which the tests never use.
    [[ $1 == sftp ]] && need+=" EYECANSEE_SSH_DIR"
    for v in $need; do
        case $v in EYECANSEE_MTP | EYECANSEE_SFTP | EYECANSEE_FTP) [[ $v == "${var[$1]}" ]] || continue ;; esac
        [[ -n "${!v:-}" ]] || { echo "$v not set"; return; }
    done
    if [[ $1 == phone ]] && ! grep -qsxF -- "$EYECANSEE_MTP" /sys/bus/usb/devices/*/serial; then
        echo "phone not connected"
    elif [[ $2 == *adb* ]] && ! command -v adb >/dev/null; then
        echo "no adb"
    elif [[ $1 == disks && $(stat -c %d "$EYECANSEE_OTHER_DISK" 2>/dev/null) == "$(stat -c %d "$tmp")" ]]; then
        echo "EYECANSEE_OTHER_DISK is on the same disk as TMPDIR"
    fi
}

# The test $2 (its whole name) in the group $1.
run() {
    local log="$tmp/log" others=() v
    # Only this group's: some tests take whichever of the three they find.
    for v in EYECANSEE_MTP EYECANSEE_SFTP EYECANSEE_FTP; do [[ $v == "${var[$1]}" ]] || others+=(-u "$v"); done
    env "${others[@]}" timeout 1800 "${cargo[@]}" test "${build[@]}" -q -- --include-ignored --exact "$2" --nocapture >"$log" 2>&1
    # A wrong name runs no test and still ends well: "1 passed" is what counts.
    if [[ $? != 0 ]] || ! grep -q '1 passed' "$log"; then
        failed+=("$1 $2") && echo "FAILED"
        # The address of a server holds its password.
        sed -E 's#(sftp|ftps|ftp)://[^ "]*#\1://…#g' "$log" | tail -n 40
    elif why=$(sed -n 's/^SKIPPED [^:]*[^ ]*: //p' "$log" | head -n 1) && [[ -n $why ]]; then
        skipped+=("$1 $2: $why") && echo "skipped: $why"
    else
        passed+=("$1 $2") && echo "passed"
    fi
}

for g in "${groups[@]}"; do
    while read -r line; do
        name=$(cut -d '`' -f 2 <<<"$line")
        # A line may name a whole module, as `killed::saved`: each of its tests.
        mapfile -t found < <(grep -E "(^|::)$name(::|\$)" "$tmp/tests")
        ((${#found[@]})) || { failed+=("$g $name") && echo "$g $name: FAILED, no such test"; continue; }
        why=$(missing "$g" "$line")
        for t in "${found[@]}"; do
            printf '%s %s: ' "$g" "$t"
            if [[ -n $why ]]; then skipped+=("$g $t: $why") && echo "skipped: $why"; else run "$g" "$t" </dev/null; fi
        done
    done < <(sed -n '/^## Every release, with the test phone/,/^## Every release, on Windows/p' tools/ignored-tests.md | grep '^[-*] `' | grep -E "(^|[^A-Z_])(${var[$g]})([^A-Z_]|\$)")
done
rm -rf "$tmp"

echo
echo "${#passed[@]} passed, ${#failed[@]} failed, ${#skipped[@]} skipped"
((${#failed[@]})) && printf '  failed: %s\n' "${failed[@]}"
((${#skipped[@]})) && printf '  skipped: %s\n' "${skipped[@]}"
((${#failed[@]} == 0))
