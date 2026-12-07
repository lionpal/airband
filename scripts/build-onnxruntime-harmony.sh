#!/bin/sh
# Build ONNX Runtime for HarmonyOS (arm64), for the listening model to run on the phone's CPU (the core's
# phonon-onnx feature). Nobody publishes an ONNX Runtime for HarmonyOS and the ort crate downloads none for it: this
# is the version the ort crate is built against, built from source with the OpenHarmony SDK's compiler, linked
# into the core whole as the downloaded ones are.
#   scripts/build-onnxruntime-harmony.sh <folder>
# leaves <folder>/arm64-v8a, which scripts/build-harmony.sh links when ORT_OHOS=<folder>.
# Takes about 5 minutes on 24 threads. Needs: git, perl, and the OpenHarmony SDK's native part (OHOS_NDK_HOME: its `native`
# folder, with llvm, sysroot, and CMake and Ninja in build-tools).
set -e
[ -n "$1" ] || { echo "usage: $0 <folder>" >&2; exit 1; }
# the version the ort crate is built against (ort-sys's own downloads are of it)
version=1.31.0
mkdir -p "$1"
out="$(cd "$1" && pwd)"
ndk="${OHOS_NDK_HOME:?set OHOS_NDK_HOME to the OpenHarmony SDK native folder}"
# the SDK's own CMake and Ninja
PATH="$ndk/build-tools/cmake/bin:$PATH"
exe=
case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) win=1; exe=.exe; ndk="$(cygpath -m "$ndk")"; out="$(cygpath -m "$out")" ;; esac
[ -d "$out/src" ] || git -c core.longpaths=true -c core.autocrlf=false clone --quiet --depth 1 --branch "v$version" \
  https://github.com/microsoft/onnxruntime.git "$out/src"

# ONNX Runtime 1.31 is written for newer compilers than the SDK's clang 15 and libc++ 15, and for glibc; what
# they lack is worked around here, in place, once:
#  - musl has no pthread_setaffinity_np (pinning ONNX Runtime's threads to chosen cores, which the core never
#    asks for): left out where clang says the target is OHOS (__OHOS__).
#  - clang 15 has no bfloat16_t outside code built for bf16, which MLAS's bfloat16 GEMM declares in shared
#    headers: that GEMM is left out on OHOS, as ONNX Runtime's own VeriSilicon build leaves it out
#    (onnxruntime/core/providers/vsinpu/patches/mlas_crosscompiling.patch). It runs only when a session asks for
#    bf16 fast math, which the listening model does not.
#  - clang 15 cannot capture a structured binding in a lambda (C++20): two are spelled out.
#  - libc++ 15 has no std::make_unique_for_overwrite, and its std::views are behind -fexperimental-library: a
#    buffer zeroed straight after is made with new, and the list of an EP library's factories is a vector.
src="$out/src/onnxruntime"
grep -q '__OHOS__' "$src/core/mlas/inc/mlas.h" || {
  sed -i 's/^#if !defined(__APPLE__) && !defined(__ANDROID__) && !defined(__wasm__) && !defined(_AIX)$/& \&\& !defined(__OHOS__)/' \
    "$src/core/platform/posix/env.cc"
  sed -i 's/^#if defined(__aarch64__) && defined(__linux__)$/& \&\& !defined(__OHOS__)/' \
    "$src/contrib_ops/cpu/nchwc_ops.h" "$src/contrib_ops/cpu/nchwc_ops.cc"
  sed -i 's/^\( *\)auto \[ptr_it, ptr_inserted\] = \(.*\);$/\1auto ptr_insert = \2;\n\1auto ptr_it = ptr_insert.first;\n\1bool ptr_inserted = ptr_insert.second;/' \
    "$src/core/session/model_editor_c_api.cc"
  sed -i 's/std::make_unique_for_overwrite<int8_t\[\]>(lut_buffer_size)/std::unique_ptr<int8_t[]>(new int8_t[lut_buffer_size])/' \
    "$src/core/mlas/lib/qlutgemm.cpp"
  perl -0pi -e 's/std::ranges::view auto GetFactories\(\) const \{.*?\n  \}/std::vector<OrtEpFactory*> GetFactories() const {\n    std::vector<OrtEpFactory*> factories;\n    for (size_t i = 0; i < GetFactoryCount(); ++i) factories.push_back(GetFactory(i));\n    return factories;\n  }/s' \
    "$src/core/session/plugin_ep/ep_library.h"
  sed -i 's/^#if defined(MLAS_TARGET_ARM64) && defined(__linux__)$/& \&\& !defined(__OHOS__)/' "$src/core/mlas/inc/mlas.h"
}
[ "$(cat "$src/core/mlas/inc/mlas.h" "$src/contrib_ops/cpu/nchwc_ops.h" "$src/contrib_ops/cpu/nchwc_ops.cc" \
  "$src/core/platform/posix/env.cc" | grep -c '__OHOS__')" = 5 ] &&
  [ "$(grep -c 'ptr_insert = ' "$src/core/session/model_editor_c_api.cc")" = 2 ] &&
  ! grep -q make_unique_for_overwrite "$src/core/mlas/lib/qlutgemm.cpp" &&
  ! grep -q 'std::views' "$src/core/session/plugin_ep/ep_library.h" ||
  { echo "ONNX Runtime's source is not as expected" >&2; exit 1; }

# HarmonyOS is Linux with musl underneath, and ONNX Runtime and the libraries it fetches (abseil, protobuf,
# cpuinfo, KleidiAI) know Linux and not OHOS: so the build is told it is for arm64 Linux, compiled by the SDK's
# clang for the OHOS target against the SDK's sysroot, as scripts/build-harmony.sh compiles the core's own C.
# (The SDK's ohos.toolchain.cmake names the system OHOS, which those libraries do not recognise.)
# The SDK's clang 15 also declares the fp16 vector intrinsics only for code built for fp16, where newer compilers
# declare them always, and MLAS includes them in code that runs on every CPU, choosing its fp16 kernels when the
# CPU has fp16: so the whole build is told the CPU has fp16 (FEAT_FP16, ARMv8.2), as the Kirin chips of the phones
# HarmonyOS NEXT runs on have (Cortex-A76 and later, and Huawei's own cores). Eigen then does its half-precision
# arithmetic with those instructions too. It adds the feature rather than naming an architecture, so the files
# MLAS builds for dotprod, i8mm and bf16 keep theirs.
fp16="-Xclang -target-feature -Xclang +fullfp16"
cat >"$out/ohos.cmake" <<EOF
set(CMAKE_SYSTEM_NAME Linux)
set(CMAKE_SYSTEM_PROCESSOR aarch64)
set(CMAKE_SYSROOT "$ndk/sysroot")
set(CMAKE_C_COMPILER "$ndk/llvm/bin/clang$exe")
set(CMAKE_CXX_COMPILER "$ndk/llvm/bin/clang++$exe")
set(CMAKE_ASM_COMPILER "$ndk/llvm/bin/clang$exe")
set(CMAKE_C_COMPILER_TARGET aarch64-linux-ohos)
set(CMAKE_CXX_COMPILER_TARGET aarch64-linux-ohos)
set(CMAKE_ASM_COMPILER_TARGET aarch64-linux-ohos)
set(CMAKE_AR "$ndk/llvm/bin/llvm-ar$exe" CACHE FILEPATH "")
set(CMAKE_RANLIB "$ndk/llvm/bin/llvm-ranlib$exe" CACHE FILEPATH "")
set(CMAKE_C_FLAGS_INIT "-D__MUSL__ -fPIC $fp16")
set(CMAKE_CXX_FLAGS_INIT "-D__MUSL__ -fPIC $fp16")
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_PACKAGE ONLY)
EOF

# static libraries only, the CPU only (with KleidiAI's arm64 kernels, as ONNX Runtime's own arm64 builds have);
# no tests, no telemetry, no Python. The layout is build.py's (<abi>/Release), where the ort crate looks.
build="$out/arm64-v8a/Release"
cmake -S "$out/src/cmake" -B "$build" -G Ninja -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_TOOLCHAIN_FILE="$out/ohos.cmake" --compile-no-warning-as-error \
  -Donnxruntime_BUILD_SHARED_LIB=OFF -Donnxruntime_BUILD_UNIT_TESTS=OFF -Donnxruntime_RUN_ONNX_TESTS=OFF \
  -Donnxruntime_BUILD_BENCHMARKS=OFF -Donnxruntime_ENABLE_PYTHON=OFF -Donnxruntime_USE_TELEMETRY=OFF \
  -Donnxruntime_USE_VCPKG=OFF -Donnxruntime_USE_KLEIDIAI=ON -Donnxruntime_USE_SVE=OFF
ninja -C "$build"
# the ort crate links re2, which nothing in this build asks for
ninja -C "$build" re2
# and looks for the libraries ONNX Runtime depends on beside its own folder, not in it
if [ -n "$win" ]; then
  [ -e "$out/arm64-v8a/_deps" ] || cmd //c "mklink /J $(cygpath -w "$out/arm64-v8a/_deps") $(cygpath -w "$build/_deps")" >/dev/null
else
  ln -sfn Release/_deps "$out/arm64-v8a/_deps"
fi
