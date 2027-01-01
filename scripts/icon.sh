#!/bin/sh
# Rebuild assets/icon.icns after changing assets/icon.svg.
set -eu
cd "$(dirname "$0")/.."

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
set="$work/icon.iconset"
mkdir "$set"
sips -s format png assets/icon.svg --out "$work/icon.png" >/dev/null
for size in 16 32 128 256 512; do
  double=$((size * 2))
  sips -z $size $size "$work/icon.png" --out "$set/icon_${size}x${size}.png" >/dev/null
  sips -z $double $double "$work/icon.png" --out "$set/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$set" -o assets/icon.icns
