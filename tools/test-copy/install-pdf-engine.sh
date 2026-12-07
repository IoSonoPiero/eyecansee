#!/usr/bin/env bash
# Puts the PDF engine built here (tools/build-pdf-engine-linux.sh) where the test copy looks for its
# add-ons, as its download would (src/component.rs, PDF), before the archive is in the release
# "components": ${XDG_DATA_HOME:-~/.local/share}/eyecansee-prova/components/pdf-engine-<version>/.
# The archive must be the one component.rs names (size and SHA-256): the test copy then sees the
# engine as downloaded, and what is tried is what will be published.
# Use: tools/test-copy/install-pdf-engine.sh [archive]
#   archive: by default <CARGO_TARGET_DIR or target>/pdf-engine-linux/<the name in component.rs>.
# Then reopen EyeCanSee prova: a missing add-on is looked for again only after a download.
# Uninstall: delete that pdf-engine-<version> folder.
set -euo pipefail
cd "$(dirname "$0")/../.."

# The Linux PDF engine of component.rs (the first PDF block; Windows' comes after it): kind,
# version, file, url, sha256, size.
block=$(awk '/^pub const PDF: Option<Component> = Some\(Component \{/{f=1} f{print} f && /^\}\);/{exit}' src/component.rs)
field() { sed -n "s/^ *$1: \"\{0,1\}\([^\",]*\)\"\{0,1\},$/\1/p" <<<"$block"; }
kind=$(field kind) version=$(field version) file=$(field file) url=$(field url) sha=$(field sha256)
size=$(field size | tr -d _)
[[ -n $kind && -n $version && -n $file && -n $url && -n $sha && -n $size ]] || { echo "PDF not found in src/component.rs" >&2; exit 1; }

gz=${1:-${CARGO_TARGET_DIR:-target}/pdf-engine-linux/${url##*/}}
[[ -f $gz ]] || { echo "$gz missing: build it with tools/build-pdf-engine-linux.sh" >&2; exit 1; }
[[ $(stat -c %s "$gz") == "$size" ]] || { echo "$gz: $(stat -c %s "$gz") bytes, component.rs says $size" >&2; exit 1; }
echo "$sha  $gz" | sha256sum -c --quiet || { echo "$gz: SHA-256 is not the one in component.rs" >&2; exit 1; }

dir=${XDG_DATA_HOME:-$HOME/.local/share}/eyecansee-prova/components
part=$dir/.part-$kind
rm -rf "$part"
mkdir -p "$part"
# Plain files at the top only, as component::untar reads them.
tar -xzf "$gz" -C "$part" --no-same-owner --no-same-permissions
[[ -z $(find "$part" -mindepth 1 -type d) ]] || { echo "$gz has folders: not a component" >&2; rm -rf "$part"; exit 1; }
chmod 755 "$part/$file"
# The other versions go, as component::remove_old does after a download.
find "$dir" -mindepth 1 -maxdepth 1 -name "$kind*" ! -name ".part-*" -exec rm -rf {} +
mv "$part" "$dir/$kind-$version"
ls -la "$dir/$kind-$version"

# The engine started from elsewhere, as EyeCanSee starts it (pdf-engine/src/protocol.rs), on a PDF
# of one page made here: it must find PDFium next to itself and draw the page with it (a red
# rectangle on white).
python3 -I - "$dir/$kind-$version/$file" <<'PY'
import os, subprocess, sys, tempfile
objs = [b"<< /Type /Catalog /Pages 2 0 R >>", b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] /Contents 4 0 R >>",
        b"<< /Length 26 >>\nstream\n1 0 0 rg 20 20 160 60 re f\nendstream"]
pdf, offsets = bytearray(b"%PDF-1.4\n"), []
for i, o in enumerate(objs, 1):
    offsets.append(len(pdf))
    pdf += b"%d 0 obj\n%s\nendobj\n" % (i, o)
xref = len(pdf)
pdf += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1) + b"".join(b"%010d 00000 n \n" % o for o in offsets)
pdf += b"trailer\n<< /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, xref)
with tempfile.TemporaryDirectory() as d:
    path = os.path.join(d, "one page.pdf").encode()
    with open(path, "wb") as f:
        f.write(pdf)
    ask = b"pages %d\n%s" % (len(path), path) + b"render 0 256 %d\n%s" % (len(path), path)
    env = {k: v for k, v in os.environ.items() if k != "LD_LIBRARY_PATH"}
    out = subprocess.run([sys.argv[1]], input=ask, capture_output=True, cwd=d, env=env, timeout=60).stdout
hello, pages, image, rgba = (out.split(b"\n", 3) + [b""] * 4)[:4]
print("engine:", hello.decode(errors="replace"), "|", pages.decode(errors="replace"), "|", image.decode(errors="replace"))
words = image.split()
ok = pages == b"pages 1" and len(words) == 4 and words[0] == b"image" and words[3] == b"pdfium" \
    and int(words[1]) * int(words[2]) * 4 == len(rgba) and max(int(words[1]), int(words[2])) == 256 \
    and b"\xff\x00\x00\xff" in rgba
sys.exit(0 if ok else "the engine did not draw the page with PDFium")
PY
echo "Installed in $dir/$kind-$version. Reopen EyeCanSee prova."
