#!/usr/bin/env bash
# Build Qell.app from a compiled binary, and zip it.
#
#   scripts/bundle-macos.sh <qell binary> <version> <out dir>
#
# The icon is assets/logo/qell-icon-graphite.icns. The app is signed ad hoc (no Apple account):
# macOS asks once before opening it — see the README.
set -euo pipefail

bin=$1
version=$2
out=$3
root=$(cd "$(dirname "$0")/.." && pwd)
app="$out/Qell.app"

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/qell"
sed "s/@VERSION@/$version/g" "$root/packaging/Info.plist" > "$app/Contents/Info.plist"

cp "$root/assets/logo/qell-icon-graphite.icns" "$app/Contents/Resources/qell.icns"

codesign --force --deep --sign - "$app"
(cd "$out" && ditto -c -k --keepParent Qell.app "Qell-$version-macos-universal.zip")
echo "$out/Qell-$version-macos-universal.zip"
