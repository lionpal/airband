#!/bin/sh
# Build the radio core for Android, generate its Kotlin module, and build the Android app (apps/android): the
# same core as the iPhone's and the desktop's, drawn with Compose.
#   scripts/build-android.sh              a debug build of both stores' apps (Play and Huawei)
#   scripts/build-android.sh --release    signed release bundles, for the stores
#   scripts/build-android.sh --core       the core and its Kotlin module alone
# Needs: Rust with the aarch64-linux-android and x86_64-linux-android targets, cargo-ndk, the Android SDK
# (ANDROID_HOME) with its NDK, and a JDK 17 or newer (JAVA_HOME).
set -e
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
sdk="${ANDROID_HOME:-$LOCALAPPDATA/Android/Sdk}"
if [ -z "$ANDROID_NDK_HOME" ]; then
  ANDROID_NDK_HOME="$(ls -d "$sdk"/ndk/* 2>/dev/null | sort -V | tail -1)"
  export ANDROID_NDK_HOME
fi
[ -d "$ANDROID_NDK_HOME" ] || { echo "no Android NDK: install one with sdkmanager \"ndk;<version>\"" >&2; exit 1; }
# where cargo builds, whole: the generator reads the library from there
rust="${CARGO_TARGET_DIR:-target}"
case "$rust" in /*|?:*) ;; *) rust="$PWD/$rust" ;; esac
# the phone's own voice (ptts, in the default features) and listening model (ONNX Runtime, linked in whole)
features="--features phonon-onnx"
generated=apps/android/Generated
rm -rf "$generated" && mkdir -p "$generated"
# Android 8 (API 26), as the app's minSdk: arm64 for phones, x86_64 for the emulator on a PC
cargo ndk -t arm64-v8a -t x86_64 -P 26 -o "$generated/jniLibs" build --release -p airband-radio $features
# the C++ runtime the listening model's ONNX Runtime is built against, beside the core that loads it
for pair in arm64-v8a:aarch64-linux-android x86_64:x86_64-linux-android; do
  cp "$(ls -d "$ANDROID_NDK_HOME"/toolchains/llvm/prebuilt/*/sysroot/usr/lib/"${pair#*:}" | head -1)/libc++_shared.so" "$generated/jniLibs/${pair%%:*}/"
done
# the generator reads the API out of a host build of the same library, with the same features
cargo build -p airband-radio $features
case "$(uname -s)" in
  Darwin) lib="$rust/debug/libairband_radio.dylib" ;;
  MINGW*|MSYS*|CYGWIN*) lib="$rust/debug/airband_radio.dll" ;;
  *) lib="$rust/debug/libairband_radio.so" ;;
esac
cargo run -q -p uniffi-bindgen -- generate --library "$lib" --language kotlin --out-dir "$generated/kotlin" --no-format
# A variant of the core's named List (ProseBlock::List) hides Kotlin's own inside the class that has it: every
# list the module names is named in full, as kotlin.collections.List.
find "$generated/kotlin" -name '*.kt' -exec perl -pi -e 's/(?<![\w.`])List</kotlin.collections.List</g' {} +
[ "$1" = "--core" ] && exit 0
cd apps/android
if [ "$1" = "--release" ]; then
  ./gradlew --quiet bundlePlayRelease bundleHuaweiRelease
else
  ./gradlew --quiet assemblePlayDebug assembleHuaweiDebug
fi
