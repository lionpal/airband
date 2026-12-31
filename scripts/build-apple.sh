#!/bin/sh
# Build the radio core for iPhone, generate its Swift module, and generate the Xcode project.
# Then: open apps/apple/Airband.xcodeproj and run it on a phone, or  scripts/build-apple.sh --device  to
# compile the app for a device from here (unsigned, as a check), or  --simulator  for the simulator.
# --mac  builds the core for the Mac instead (Apple silicon) and compiles the Mac app (unsigned, into
# apps/apple/build), the same screens over the same core. --mac-core does the same up to the Xcode project and
# compiles nothing (scripts/testflight-mac.sh archives it).
set -e
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
# the oldest iPhone software the app runs on: the C parts of the Rust core are compiled for it too, not for
# whatever this Mac's SDK is
export IPHONEOS_DEPLOYMENT_TARGET=18.0
# where cargo builds, whole: the generator and the app read the libraries from there, not from a stale target/
rust="${CARGO_TARGET_DIR:-target}"
case "$rust" in /*) ;; *) rust="$PWD/$rust" ;; esac
if [ "$1" = "--mac" ] || [ "$1" = "--mac-core" ]; then
  # the oldest macOS the Mac app runs on: the listening model needs 15, as on the phone it needs iOS 18
  export MACOSX_DEPLOYMENT_TARGET=15.0
  # Apple silicon only: the listening model's package (PhononCoreML) uses Float16, which an Intel Mac has not
  cargo build --release -p airband-radio --target aarch64-apple-darwin
else
  cargo build --release -p airband-radio --target aarch64-apple-ios
  # and for the simulator, which the project links when it builds for one. For the end-to-end suites
  # (tools/e2e-phone.py) with the stand-ins in it, which reach this machine in the listening services' place: only
  # ever into the folder those suites build in, never one a build he installs is made from
  if [ -n "$AIRBAND_STAND_INS" ]; then
    case "$rust" in */stand-ins) ;; *) echo "AIRBAND_STAND_INS builds only into a target folder named stand-ins" >&2; exit 1 ;; esac
    cargo build --release -p airband-radio --target aarch64-apple-ios-sim --features stand-ins
  else
    cargo build --release -p airband-radio --target aarch64-apple-ios-sim
  fi
fi
# the generator reads the API out of a host build of the same library
cargo build -p airband-radio
rm -rf apps/apple/Generated && mkdir -p apps/apple/Generated
cargo run -q -p uniffi-bindgen -- generate --library "$rust/debug/libairband_radio.dylib" --language swift --out-dir apps/apple/Generated
# one Swift file and one C module for each crate whose types the phone sees (the core's, and the phone core's)
cat apps/apple/Generated/*FFI.modulemap > apps/apple/Generated/module.modulemap
rm apps/apple/Generated/*FFI.modulemap
(cd apps/apple && xcodegen generate --quiet)
# Core AI (iOS 27, macOS 27) is linked weakly, but only an SDK that has it can link it at all: an older Xcode,
# such as CI's, builds without it (the Swift that uses it is left out there by `canImport(CoreAI)`)
coreai() { [ -d "$(xcrun --sdk "$1" --show-sdk-path)/System/Library/Frameworks/CoreAI.framework" ] || echo "AIRBAND_WEAK_COREAI="; }
if [ "$1" = "--device" ]; then
  # by generic iOS destination so the embedded watchOS target builds with its own watchos SDK
  (cd apps/apple && xcodebuild -project Airband.xcodeproj -scheme Airband -configuration Release -destination 'generic/platform=iOS' CODE_SIGNING_ALLOWED=NO SYMROOT="$PWD/build" AIRBAND_RUST_TARGET="$rust" $(coreai iphoneos) build)
elif [ "$1" = "--mac" ]; then
  # no index store: with the listening package's C targets in a Debug build, Xcode 27.2 gives clang an index folder
  # named "-I<path>" and the build stops; nothing here reads the index
  (cd apps/apple && xcodebuild -project Airband.xcodeproj -target AirbandMac -configuration "${AIRBAND_MAC_CONFIGURATION:-Debug}" -sdk macosx ARCHS=arm64 CODE_SIGNING_ALLOWED=NO COMPILER_INDEX_STORE_ENABLE=NO SYMROOT="$PWD/build" AIRBAND_RUST_TARGET="$rust" $(coreai macosx) build)
elif [ "$1" = "--simulator" ]; then
  (cd apps/apple && xcodebuild -project Airband.xcodeproj -scheme Airband -configuration Debug -destination 'generic/platform=iOS Simulator' ARCHS=arm64 CODE_SIGNING_ALLOWED=NO SYMROOT="$PWD/build" AIRBAND_RUST_TARGET="$rust" build)
fi
