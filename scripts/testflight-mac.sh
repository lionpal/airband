#!/usr/bin/env bash
# Build the Mac app and send it to TestFlight, under the same app in App Store Connect as the iPhone's
# (dev.airband.app, one purchase for both).
#
#   scripts/testflight-mac.sh            build number = one more than the last, then archive, export, upload
#   scripts/testflight-mac.sh archive    stop after the archive (a check that it builds and signs)
#   scripts/testflight-mac.sh upload     upload the .pkg already exported, without rebuilding
#
# Needs what scripts/testflight.sh needs (the App Store Connect API key in apps/apple/.env.testflight, XcodeGen),
# and the macOS platform added to the app in App Store Connect (it is). Signing is Xcode's automatic signing,
# through the same key: it makes or fetches the Mac profile, and the Mac installer certificate the .pkg is
# signed with.
#
# The build number is the iPhone's: one counter in project.yml for both, so each upload, of either, takes the
# next one.
#
# Where it builds: MAC_BUILD (default apps/apple/build/mac). Put it on a disk with room; what it leaves there
# can be deleted once the upload is done.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP="$ROOT/apps/apple"
BUILD="${MAC_BUILD:-$APP/build/mac}"
ARCHIVE="$BUILD/AirbandMac.xcarchive"
TEAM_ID="${TEAM_ID:-6LYK439Z4F}"
# shellcheck disable=SC1091
[[ -f "$APP/.env.testflight" ]] && source "$APP/.env.testflight"
: "${ASC_KEY_ID:?set ASC_KEY_ID (apps/apple/.env.testflight)}" "${ASC_ISSUER_ID:?set ASC_ISSUER_ID}" "${ASC_KEY_PATH:?set ASC_KEY_PATH}"
# Xcode signs through the key: it makes the profile, and registers this Mac for the archive's development signing
AUTH=(-allowProvisioningUpdates -authenticationKeyPath "$ASC_KEY_PATH" -authenticationKeyID "$ASC_KEY_ID" -authenticationKeyIssuerID "$ASC_ISSUER_ID")

upload() {
  local pkg; pkg="$(find "$BUILD/export" -name '*.pkg' 2>/dev/null | head -1)"
  [[ -n "$pkg" ]] || { echo "✗ no .pkg to upload; run scripts/testflight-mac.sh first"; exit 1; }
  echo "▸ Uploading $(basename "$pkg") to TestFlight…"
  # altool finds the key by its id in ~/.appstoreconnect/private_keys
  mkdir -p "$HOME/.appstoreconnect/private_keys"
  [[ -f "$HOME/.appstoreconnect/private_keys/AuthKey_$ASC_KEY_ID.p8" ]] || cp "$ASC_KEY_PATH" "$HOME/.appstoreconnect/private_keys/AuthKey_$ASC_KEY_ID.p8"
  xcrun altool --upload-app --type macos --file "$pkg" --apiKey "$ASC_KEY_ID" --apiIssuer "$ASC_ISSUER_ID"
  echo "✓ uploaded. It appears in App Store Connect → TestFlight → macOS once Apple has processed it."
}
if [[ "${1:-}" == "upload" ]]; then upload; exit 0; fi

# every upload needs a build number Apple has not seen: one more than the number in project.yml
if [[ "${1:-}" != "archive" ]]; then
  current="$(sed -n 's/^ *CURRENT_PROJECT_VERSION: "\([0-9]*\)"/\1/p' "$APP/project.yml")"
  next=$((current + 1))
  sed -i '' "s/CURRENT_PROJECT_VERSION: \"$current\"/CURRENT_PROJECT_VERSION: \"$next\"/" "$APP/project.yml"
  echo "▸ build number $next"
fi

echo "▸ Rust core, Swift module, Xcode project…"
"$ROOT/scripts/build-apple.sh" --mac-core
# the archive links the core where that build put it (build-apple.sh reads CARGO_TARGET_DIR the same way)
RUST_TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
case "$RUST_TARGET" in /*) ;; *) RUST_TARGET="$ROOT/$RUST_TARGET" ;; esac

echo "▸ Archiving…"
mkdir -p "$BUILD"
# an archive left from an earlier run must never pass for this one
rm -rf "$ARCHIVE"
# Apple silicon only, the packages too (the listening model's uses Float16, which an Intel Mac has not).
# The build's own status decides, not the filter on its output (pipefail is on; grep finding nothing is not a failure)
xcodebuild -project "$APP/Airband.xcodeproj" -scheme AirbandMac -configuration Release -destination 'generic/platform=macOS' \
  -derivedDataPath "$BUILD/DerivedData" -archivePath "$ARCHIVE" AIRBAND_RUST_TARGET="$RUST_TARGET" \
  ARCHS=arm64 DEVELOPMENT_TEAM="$TEAM_ID" CODE_SIGN_STYLE=Automatic "${AUTH[@]}" archive | { grep -E "error:|ARCHIVE (SUCCEEDED|FAILED)" || true; }
[[ -d "$ARCHIVE" ]] || { echo "✗ no archive was made"; exit 1; }
# what the Mac App Store needs it signed with, read from the signature (the entitlements as the plist they are)
codesign -d --entitlements - --xml "$ARCHIVE/Products/Applications/Airband.app" 2>/dev/null > "$BUILD/entitlements.plist"
python3 - "$BUILD/entitlements.plist" <<'PY'
import plistlib, sys
e = plistlib.load(open(sys.argv[1], "rb"))
need = ["com.apple.security.app-sandbox", "com.apple.security.network.client", "com.apple.security.device.audio-input"]
missing = [k for k in need if e.get(k) is not True] + [g for g in ("dev.airband.shared", "dev.airband.private") if not any(x.endswith("." + g) for x in e.get("keychain-access-groups", []))]
sys.exit(f"✗ the archive is not signed with {', '.join(missing)}" if missing else 0)
PY
echo "✓ $ARCHIVE"
[[ "${1:-}" == "archive" ]] && exit 0

echo "▸ Exporting…"
cat > "$BUILD/ExportOptions.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>method</key><string>app-store-connect</string>
  <key>teamID</key><string>$TEAM_ID</string>
  <key>signingStyle</key><string>automatic</string>
  <key>uploadSymbols</key><true/>
  <key>destination</key><string>export</string>
</dict></plist>
PLIST
rm -rf "$BUILD/export"
xcodebuild -exportArchive -archivePath "$ARCHIVE" -exportOptionsPlist "$BUILD/ExportOptions.plist" -exportPath "$BUILD/export" "${AUTH[@]}" \
  | { grep -E "error|EXPORT (SUCCEEDED|FAILED)" || true; }
PKG="$(find "$BUILD/export" -name '*.pkg' | head -1)"
[[ -n "$PKG" ]] || { echo "✗ no .pkg was exported"; exit 1; }
echo "✓ $PKG"

upload
