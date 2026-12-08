#!/bin/sh
# Build ONNX Runtime for Android with WebGPU in it (Dawn, over Vulkan), for the listening model to run on the
# phone's GPU (the core's phonon-onnx-webgpu feature). The ONNX Runtime the ort crate downloads for Android has no
# GPU in it; this one is the same version, built from source, linked into the core whole as the downloaded one is.
#   scripts/build-onnxruntime-android.sh <folder>
# leaves <folder>/arm64-v8a and <folder>/x86_64, which scripts/build-android.sh links when ORT_WEBGPU=<folder>.
# Takes about 40 minutes an ABI. Needs: git, Python 3, the Android SDK (ANDROID_HOME) with its NDK, and CMake and
# Ninja (pip install cmake ninja will do).
set -e
[ -n "$1" ] || { echo "usage: $0 <folder>" >&2; exit 1; }
# the version the ort crate is built against (ort-sys's own downloads are of it)
version=1.31.0
mkdir -p "$1"
out="$(cd "$1" && pwd)"
sdk="${ANDROID_HOME:-$LOCALAPPDATA/Android/Sdk}"
ndk="${ANDROID_NDK_HOME:-$(ls -d "$sdk"/ndk/* 2>/dev/null | sort -V | tail -1)}"
[ -d "$ndk" ] || { echo "no Android NDK" >&2; exit 1; }
case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) win=1; sdk="$(cygpath -m "$sdk")"; ndk="$(cygpath -m "$ndk")"; out="$(cygpath -m "$out")" ;; esac
[ -d "$out/src" ] || git clone --quiet --depth 1 --branch "v$version" https://github.com/microsoft/onnxruntime.git "$out/src"
for abi in arm64-v8a x86_64; do
  # Android 8 (API 26), as the app's minSdk; no tests, no telemetry
  (cd "$out/src" && python tools/ci_build/build.py --build_dir "$out/$abi" --config Release --android \
    --android_sdk_path "$sdk" --android_ndk_path "$ndk" --android_abi "$abi" --android_api 26 \
    --use_webgpu --no_telemetry --cmake_generator Ninja --parallel --skip_tests --skip_submodule_sync \
    --compile_no_warning_as_error --cmake_extra_defines onnxruntime_BUILD_UNIT_TESTS=OFF)
  # the ort crate links re2, which nothing in this build asks for
  ninja -C "$out/$abi/Release" re2
  # and looks for the libraries ONNX Runtime depends on beside its own folder, not in it
  if [ -n "$win" ]; then
    [ -e "$out/$abi/_deps" ] || cmd //c "mklink /J $(cygpath -w "$out/$abi/_deps") $(cygpath -w "$out/$abi/Release/_deps")" >/dev/null
  else
    ln -sfn Release/_deps "$out/$abi/_deps"
  fi
done
