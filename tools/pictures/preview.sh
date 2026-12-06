#!/bin/sh
# Draws the app's own symbols beside SF's, to check them by eye: tools/pictures/preview.sh out.png sf:star asset:face.cat ...
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d "${TMPDIR:-/tmp}/pictures.XXXXXX")
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/Preview.bundle/Contents/Resources"
printf '<?xml version="1.0" encoding="UTF-8"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>x.preview</string></dict></plist>' > "$work/Preview.bundle/Contents/Info.plist"
xcrun actool "$here/../../apps/apple/Resources/Assets.xcassets" --compile "$work/Preview.bundle/Contents/Resources" --platform macosx --minimum-deployment-target 15.0 --output-partial-info-plist "$work/p.plist" >/dev/null
out=$1; shift
swift "$here/preview.swift" "$work/Preview.bundle" "$out" "$@"
