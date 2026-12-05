#!/usr/bin/env bash
# Build the Mac app and send it to TestFlight, under the same app in App Store Connect as the iPhone's
# (dev.airband.app, one purchase for both).
#
#   scripts/testflight-mac.sh            build number = one more than the last, then archive, export, upload
#   scripts/testflight-mac.sh archive    stop after the archive (a check that it builds and signs)
#   scripts/testflight-mac.sh export     export the archive already made, and upload it
#   scripts/testflight-mac.sh upload     upload the .pkg already exported, without rebuilding
#
# Needs what scripts/testflight.sh needs (the App Store Connect API key in apps/apple/.env.testflight, XcodeGen),
# and the macOS platform added to the app in App Store Connect (it is). Two signings:
#   - the archive: Xcode's automatic signing through the same key (a development signature; it registers
#     nothing new once this Mac is on the team's devices)
#   - the export for the Mac App Store: an "Apple Distribution" certificate (AIRBAND_MAC_SIGN to name another,
#     by the name the keychain shows), a Mac App Store profile made here each time against it, and the Mac installer
#     certificate the .pkg is signed with ("3rd Party Mac Developer Installer", in a keychain of its own: below). The key
#     has no cloud signing permission, so Xcode cannot make either of those itself.
#
# The build number is the iPhone's: one counter in project.yml for both, so each upload, of either, takes the
# next one.
#
# Where it builds: MAC_BUILD (default apps/apple/build/mac). Put it on a disk with room; what it leaves there
# can be deleted once the upload is done. The archive and the .pkg are made in MAC_OUT (default a folder in
# $TMPDIR), which must be a disk that keeps file permissions (not ExFAT): Apple refuses a package whose files
# only their owner can read. Deleted once the upload is done.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP="$ROOT/apps/apple"
BUILD="${MAC_BUILD:-$APP/build/mac}"
OUT="${MAC_OUT:-${TMPDIR:-/tmp}/airband-mac-testflight}"
ARCHIVE="$OUT/AirbandMac.xcarchive"
TEAM_ID="${TEAM_ID:-6LYK439Z4F}"
# shellcheck disable=SC1091
[[ -f "$APP/.env.testflight" ]] && source "$APP/.env.testflight"
: "${ASC_KEY_ID:?set ASC_KEY_ID (apps/apple/.env.testflight)}" "${ASC_ISSUER_ID:?set ASC_ISSUER_ID}" "${ASC_KEY_PATH:?set ASC_KEY_PATH}"
# Xcode signs through the key: it makes the profile, and registers this Mac for the archive's development signing
AUTH=(-allowProvisioningUpdates -authenticationKeyPath "$ASC_KEY_PATH" -authenticationKeyID "$ASC_KEY_ID" -authenticationKeyIssuerID "$ASC_ISSUER_ID")

upload() {
  local pkg; pkg="$(find "$OUT/export" -name '*.pkg' 2>/dev/null | head -1)"
  [[ -n "$pkg" ]] || { echo "✗ no .pkg to upload; run scripts/testflight-mac.sh first"; exit 1; }
  echo "▸ Uploading $(basename "$pkg") to TestFlight…"
  # altool finds the key by its id in ~/.appstoreconnect/private_keys
  mkdir -p "$HOME/.appstoreconnect/private_keys"
  [[ -f "$HOME/.appstoreconnect/private_keys/AuthKey_$ASC_KEY_ID.p8" ]] || cp "$ASC_KEY_PATH" "$HOME/.appstoreconnect/private_keys/AuthKey_$ASC_KEY_ID.p8"
  xcrun altool --upload-app --type macos --file "$pkg" --apiKey "$ASC_KEY_ID" --apiIssuer "$ASC_ISSUER_ID"
  echo "✓ uploaded. It appears in App Store Connect → TestFlight → macOS once Apple has processed it."
  rm -rf "$OUT"
}
if [[ "${1:-}" == "upload" ]]; then upload; exit 0; fi

if [[ "${1:-}" != "export" ]]; then # the build and its archive (`export` takes the one already made)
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
mkdir -p "$BUILD" "$OUT"
# an archive left from an earlier run must never pass for this one
rm -rf "$ARCHIVE"
# Apple silicon only, the packages too (the listening model's uses Float16, which an Intel Mac has not).
# The build's own status decides, not the filter on its output (pipefail is on; grep finding nothing is not a failure)
xcodebuild -project "$APP/Airband.xcodeproj" -scheme AirbandMac -configuration Release -destination 'generic/platform=macOS' \
  -derivedDataPath "$BUILD/DerivedData" -archivePath "$ARCHIVE" AIRBAND_RUST_TARGET="$RUST_TARGET" \
  ARCHS=arm64 DEVELOPMENT_TEAM="$TEAM_ID" CODE_SIGN_STYLE=Automatic "${AUTH[@]}" archive | { grep -E "error:|ARCHIVE (SUCCEEDED|FAILED)" || true; }
[[ -d "$ARCHIVE" ]] || { echo "✗ no archive was made"; exit 1; }
# readable by anyone, as an installed app must be (the signature does not cover a file's permissions)
chmod -R go+rX "$ARCHIVE"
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
fi

echo "▸ Mac App Store profile…"
SIGN_AS="${AIRBAND_MAC_SIGN:-Apple Distribution}"
INSTALLER="${AIRBAND_MAC_INSTALLER:-3rd Party Mac Developer Installer}"
# The installer certificate is kept in a keychain of its own, named in apps/apple/.env.testflight with its
# password, so that productbuild may use its key without asking (a key in the login keychain can be opened to
# productbuild only with his login password). That keychain is opened, and searched first while this runs.
: "${AIRBAND_MAC_INSTALLER_KEYCHAIN:?set AIRBAND_MAC_INSTALLER_KEYCHAIN and its _PASSWORD (apps/apple/.env.testflight)}" "${AIRBAND_MAC_INSTALLER_KEYCHAIN_PASSWORD:?}"
security unlock-keychain -p "$AIRBAND_MAC_INSTALLER_KEYCHAIN_PASSWORD" "$AIRBAND_MAC_INSTALLER_KEYCHAIN"
SEARCHED=()
while IFS= read -r k; do k="${k#"${k%%[![:space:]]*}"}"; k="${k#\"}"; SEARCHED+=("${k%\"}"); done < <(security list-keychains -d user)
restore_search() { security list-keychains -d user -s "${SEARCHED[@]}"; }
trap restore_search EXIT
security list-keychains -d user -s "$AIRBAND_MAC_INSTALLER_KEYCHAIN" "${SEARCHED[@]}"
security find-identity -v "$AIRBAND_MAC_INSTALLER_KEYCHAIN" | grep -q "$INSTALLER" || { echo "✗ no \"$INSTALLER\" certificate in $AIRBAND_MAC_INSTALLER_KEYCHAIN"; exit 1; }
# the profile is made with the distribution certificate this Mac holds (an "Apple Distribution" one, for every
# platform; the iPhone's AIRBAND_IOS_SIGN may name one for iOS only), found by
# its serial number
serial="$(security find-certificate -c "$SIGN_AS" -p | openssl x509 -noout -serial | cut -d= -f2)"
mkdir -p "$BUILD/profiles"
PROFILE="$(python3 "$ROOT/scripts/apple-ids.py" mac-profile "$(python3 "$ROOT/scripts/apple-ids.py" certificate "$serial")" "$BUILD/profiles/airband_mac_appstore.provisionprofile")"
# where Xcode finds a profile by its name
PROFILES="$HOME/Library/Developer/Xcode/UserData/Provisioning Profiles"
mkdir -p "$PROFILES"
uuid="$(security cms -D -i "$BUILD/profiles/airband_mac_appstore.provisionprofile" | plutil -extract UUID raw -)"
cp "$BUILD/profiles/airband_mac_appstore.provisionprofile" "$PROFILES/$uuid.provisionprofile"
echo "✓ $PROFILE"

echo "▸ Exporting…"
cat > "$BUILD/ExportOptions.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>method</key><string>app-store-connect</string>
  <key>teamID</key><string>$TEAM_ID</string>
  <key>signingStyle</key><string>manual</string>
  <key>signingCertificate</key><string>$SIGN_AS</string>
  <key>installerSigningCertificate</key><string>$INSTALLER</string>
  <key>provisioningProfiles</key><dict><key>dev.airband.app</key><string>$PROFILE</string></dict>
  <key>uploadSymbols</key><true/>
  <key>destination</key><string>export</string>
</dict></plist>
PLIST
rm -rf "$OUT/export"
xcodebuild -exportArchive -archivePath "$ARCHIVE" -exportOptionsPlist "$BUILD/ExportOptions.plist" -exportPath "$OUT/export" \
  | { grep -E "error|EXPORT (SUCCEEDED|FAILED)" || true; }
PKG="$(find "$OUT/export" -name '*.pkg' | head -1)"
[[ -n "$PKG" ]] || { echo "✗ no .pkg was exported"; exit 1; }
echo "✓ $PKG"

upload
