#!/bin/sh
# Brings the Chocolatey package to a published release of EyeCanSee:
#   tools/chocolatey/update.sh 0.79.0
# It writes the new version in place of the old one (nuspec, links to the release, the icon and the
# licence) and the installer's SHA-256 that GitHub shows for the release (its "digest").
# Then, on Windows, `choco pack` and, by the maintainer in person, `choco push`.
set -eu
new=$1
dir=$(dirname "$0")
nuspec=$dir/eyecansee.nuspec
install=$dir/tools/chocolateyInstall.ps1
old=$(sed -n 's:.*<version>\(.*\)</version>.*:\1:p' "$nuspec")
setup=EyeCanSee-$new-windows-x64-setup.exe
sum=$(gh release view "v$new" --repo IoSonoPiero/eyecansee --json assets \
  -q ".assets[] | select(.name == \"$setup\") | .digest")
sum=${sum#sha256:}
if ! printf '%s' "$sum" | grep -Eqx '[0-9a-f]{64}'; then
  echo "no SHA-256 for $setup in release v$new" >&2
  exit 1
fi
re=$(printf '%s' "$old" | sed 's/\./\\./g')
sed -i "s/$re/$new/g" "$nuspec" "$install"
sed -i "s/checksum64 *= '[0-9a-f]*'/checksum64     = '$sum'/" "$install"
echo "eyecansee $old -> $new, sha256 $sum"
