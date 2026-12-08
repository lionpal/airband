#!/bin/sh
# Build the radio core for Android, generate its Kotlin module, and build the Android app (apps/android): the
# same core as the iPhone's and the desktop's, drawn with Compose.
#   scripts/build-android.sh              a debug build of both stores' apps (Play and Huawei)
#   scripts/build-android.sh --release    signed release bundles, for the stores
#   scripts/build-android.sh --core       the core and its Kotlin module alone
# The listening model runs on the phone's GPU where it can (WebGPU, the CPU where it fails): that takes ONNX Runtime
# built from source with WebGPU, by scripts/build-onnxruntime-android.sh, in ORT_WEBGPU or else
# ~/.cache/airband/ortbuild. A release needs it; a debug build without it uses the downloaded ONNX Runtime, CPU only.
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
[ -n "$ORT_WEBGPU" ] || ORT_WEBGPU="$HOME/.cache/airband/ortbuild"
if [ ! -d "$ORT_WEBGPU/arm64-v8a/Release" ] || [ ! -d "$ORT_WEBGPU/x86_64/Release" ]; then
  [ "$1" = "--release" ] && { echo "no ONNX Runtime with WebGPU in $ORT_WEBGPU: build it with scripts/build-onnxruntime-android.sh $ORT_WEBGPU" >&2; exit 1; }
  echo "no ONNX Runtime with WebGPU in $ORT_WEBGPU: listening on the CPU only in this build" >&2
  ORT_WEBGPU=
fi
if [ -z "$ORT_WEBGPU" ]; then
  cargo ndk -t arm64-v8a -t x86_64 -P 26 -o "$generated/jniLibs" build --release -p airband-radio $features
else
  # ORT_WEBGPU=<folder made by scripts/build-onnxruntime-android.sh>: the listening model on the phone's GPU where
  # it takes it, linked against that ONNX Runtime, one ABI at a time (each has its own)
  for abi in arm64-v8a x86_64; do
    lib="$ORT_WEBGPU/$abi/Release"
    case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) lib="$(cygpath -m "$lib")" ;; esac
    # Dawn's logging and timing, which its own libraries need after the ort crate has listed them
    dawn="$lib/_deps/dawn-build/src"
    after="-C link-arg=$dawn/dawn/common/libdawn_common.a -C link-arg=$dawn/utils/libdawn_shared_utils.a -C link-arg=$dawn/dawn/utils/libdawn_system_utils.a"
    ORT_LIB_PATH="$lib" RUSTFLAGS="$after" cargo ndk -t "$abi" -P 26 -o "$generated/jniLibs" build --release -p airband-radio $features,phonon-onnx-webgpu
  done
fi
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
