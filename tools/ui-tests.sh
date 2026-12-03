#!/bin/sh
# What he sees on the phone, screen by screen, before a release: the app's UI tests (apps/apple/UITests), which
# drive the app in its demo as he would, on an iPhone simulator made for this run alone and deleted at the end.
#   tools/ui-tests.sh                              a few minutes the first time (the app is built), no computer paired
#   AIRBAND_UI_ONLY=SettingsUITests tools/ui-tests.sh    just these tests (Class or Class/test, comma-separated)
#
# The core's tests and the phone end to end (tools/e2e-phone.py) drive the Rust core and never SwiftUI; these
# catch a page that empties once it is shown, the keyboard over the newest message, a way back that does not
# go back.
#
# The simulator is made only with 12 GB free on the Mac's disk, and shut down if it falls below 8 GB while it
# runs (tools/simulator.py, for the same reasons). What it keeps lives in a disk image beside the build, not on
# the Mac's own disk; Spotlight, Siri and dictation are turned off inside it.
set -eu
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
rust="${CARGO_TARGET_DIR:-target}"
case "$rust" in /*) ;; *) rust="$PWD/$rust" ;; esac
room=12
floor=8
free_gb() { df -k / | awk 'NR == 2 { print int($4 * 1024 / 1000000000) }'; }
[ "$(free_gb)" -ge "$room" ] || { echo "The Mac's disk has $room GB free before a simulator is made (it has $(free_gb) GB)" >&2; exit 1; }

# The Rust core for the simulator, the Swift it is reached by, and the Xcode project: cargo builds only what changed
scripts/build-apple.sh

work=$(mktemp -d "${TMPDIR:-/tmp}/airband-ui.XXXXXX")
derived="${AIRBAND_UI_DERIVED:-$rust/ui-tests-derived}"
image="${AIRBAND_UI_SIMS:-$rust/ui-tests-sims.sparsebundle}"
mounted="$work/sims"
udid=""
watcher=""
kept=""
# ended however the run ends: the watcher stopped, the simulator shut down and deleted, its image let go
end() {
  [ -z "$watcher" ] || kill "$watcher" 2>/dev/null || true
  if [ -n "$udid" ]; then
    xcrun simctl shutdown "$udid" 2>/dev/null || true
    xcrun simctl delete "$udid" 2>/dev/null || true
  fi
  [ -z "$kept" ] || rm -rf "$kept"
  [ ! -d "$mounted" ] || hdiutil detach "$mounted" >/dev/null 2>&1 || true
  echo "The run's logs and results: $work"
}
trap end EXIT
trap 'exit 1' INT TERM

# the newest iOS this Xcode has, and the newest iPhone it supports
set -- $(xcrun simctl list runtimes -j | python3 -I -c '
import json, sys
rs = [r for r in json.load(sys.stdin)["runtimes"] if r["platform"] == "iOS" and r["isAvailable"]]
r = max(rs, key=lambda r: tuple(int(p) for p in r["version"].split(".")))
phones = [t["identifier"] for t in r["supportedDeviceTypes"] if t.get("productFamily") == "iPhone"]
print(r["identifier"], phones[0])')
runtime=$1
phone=$2
udid=$(xcrun simctl create "airband ui $(od -An -N4 -tx1 /dev/urandom | tr -d ' ')" "$phone" "$runtime")
# what it keeps, in an APFS image beside the build: xcodebuild reaches only simulators in the usual set, so the
# device stays listed there and its data folder points into the image. Where this process may not attach a disk
# image, it stays on the Mac's disk, under the same watch.
data="$HOME/Library/Developer/CoreSimulator/Devices/$udid/data"
[ -d "$image" ] || hdiutil create -size 30g -type SPARSEBUNDLE -fs APFS -volname airband-ui-sims "$image" >/dev/null || true
mkdir -p "$mounted"
if hdiutil attach -nobrowse -mountpoint "$mounted" "$image" >/dev/null 2>&1; then
  kept="$mounted/$udid"
  mv "$data" "$kept"
  ln -s "$kept" "$data"
else
  rmdir "$mounted"
  echo "The disk image could not be attached: the simulator keeps its data on the Mac's disk"
fi
# no Siri and no dictation, said before it first boots: left on, a new simulator fetches gigabytes of their assets
mkdir -p "$data/Library/Preferences"
defaults write "$data/Library/Preferences/com.apple.assistant.support" "Assistant Enabled" -bool false
defaults write "$data/Library/Preferences/com.apple.assistant.support" "Dictation Enabled" -bool false
defaults write "$data/Library/Preferences/com.apple.keyboard.preferences" KeyboardDictationEnabled -bool false
xcrun simctl boot "$udid"
xcrun simctl bootstatus "$udid" -b >/dev/null
# the disk watched while it runs: below the floor, the simulator is shut down and the run fails
(
  while sleep 5; do
    if [ "$(free_gb)" -lt "$floor" ]; then
      echo "STOPPED: the Mac's disk is down to $(free_gb) GB free (the floor is $floor GB): the simulator is shut down" >&2
      xcrun simctl shutdown "$udid"
      exit
    fi
  done
) &
watcher=$!
# Spotlight's services inside the simulator, off for good (tools/simulator.py says why)
for label in com.apple.corespotlightservice com.apple.fileindexerd com.apple.searchd com.apple.searchtoold com.apple.spotlightknowledged com.apple.spotlightknowledged.updater; do
  xcrun simctl spawn "$udid" launchctl disable "system/$label" 2>/dev/null || true
  xcrun simctl spawn "$udid" launchctl bootout "system/$label" 2>/dev/null || true
done
# and again inside it, now it runs
for key in "Assistant Enabled" "Dictation Enabled"; do
  xcrun simctl spawn "$udid" defaults write com.apple.assistant.support "$key" -bool false
done
xcrun simctl spawn "$udid" defaults write com.apple.keyboard.preferences KeyboardDictationEnabled -bool false

only=""
for t in $(printf '%s' "${AIRBAND_UI_ONLY:-}" | tr ',' ' '); do only="$only -only-testing:AirbandUITests/$t"; done
echo "The app's UI tests on $phone, $runtime"
status=0
# shellcheck disable=SC2086
xcodebuild test -project apps/apple/Airband.xcodeproj -scheme AirbandUITests -destination "id=$udid" \
  -derivedDataPath "$derived" -resultBundlePath "$work/tests.xcresult" -collect-test-diagnostics never \
  AIRBAND_RUST_TARGET="$rust" $only > "$work/xcodebuild.log" 2>&1 || status=$?
# each test and what it came to, as the result bundle has it
xcrun xcresulttool get test-results tests --path "$work/tests.xcresult" 2>/dev/null | python3 -I -c '
import json, sys
def cases(nodes):
    for n in nodes:
        if n.get("nodeType") == "Test Case":
            yield n
        yield from cases(n.get("children", []))
for c in cases(json.load(sys.stdin).get("testNodes", [])):
    why = "; ".join(f.get("name", "") for f in c.get("children", []) if f.get("nodeType") == "Failure Message")
    result, name = c.get("result", "?"), c.get("nodeIdentifier") or c.get("name")
    print(f"  {result:<8} {name}" + (f"   [{why}]" if why else ""))
' || { echo "xcodebuild left no result bundle that can be read:"; tail -30 "$work/xcodebuild.log"; }
[ "$status" -eq 0 ] && echo "The UI tests passed." || echo "The UI tests failed (xcodebuild ended with $status): $work/xcodebuild.log"
exit "$status"
