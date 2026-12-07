#!/bin/sh
# Build the radio core for HarmonyOS (HarmonyOS NEXT: ArkTS apps, no Android), generate its ArkTS module, and put
# both where the app (apps/harmony) loads them: the same core as the iPhone's, Android's and the desktop's, drawn
# with ArkUI.
#   scripts/build-harmony.sh            the core and its ArkTS module, then the app if hvigor is there
#   scripts/build-harmony.sh --core     the core and its ArkTS module alone
#   ORT_OHOS=<folder> scripts/build-harmony.sh ...   with the listening model on the phone's CPU (Fermion Phonon
#                                       2.5, ONNX Runtime linked in whole; see scripts/build-onnxruntime-harmony.sh)
# Needs: Rust with the aarch64-unknown-linux-ohos target, and the OpenHarmony SDK's native part (OHOS_NDK_HOME:
# its `native` folder, with llvm and sysroot). The app itself is built with DevEco Studio's hvigor.
set -e
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
ndk="${OHOS_NDK_HOME:?set OHOS_NDK_HOME to the OpenHarmony SDK native folder}"
rust="${CARGO_TARGET_DIR:-target}"
case "$rust" in /*|?:*) ;; *) rust="$PWD/$rust" ;; esac
generated=apps/harmony/Generated
rm -rf "$generated" && mkdir -p "$generated"

# the generator reads the API out of a host build of the same library, with the same features
cargo build -q -p airband-radio --no-default-features
case "$(uname -s)" in
  Darwin) lib="$rust/debug/libairband_radio.dylib" ;;
  MINGW*|MSYS*|CYGWIN*) lib="$rust/debug/airband_radio.dll" ;;
  *) lib="$rust/debug/libairband_radio.so" ;;
esac
# the host's calls that wait (the speaker, the microphone, the vault) are answered in Rust (crates/airband-ohos)
cargo run -q -p uniffi-bindgen -- arkts "$lib" "$generated" \
  --native DeskHost.play,DeskHost.record_start,DeskHost.record_read,DeskHost.record_stop,DeskHost.watching,DeskHost.vault

# the compiler the SDK ships, for the C the crates build (ring) and the link; a batch file where a build script
# cannot start a shell script
wrap="$rust/ohos-cc"
mkdir -p "$wrap"
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*)
    n=$(cygpath -m "$ndk")
    for t in clang clang++; do
      printf '@echo off\r\n"%s/llvm/bin/%s.exe" -target aarch64-linux-ohos "--sysroot=%s/sysroot" -D__MUSL__ %%*\r\n' "$n" "$t" "$n" >"$wrap/$t.cmd"
    done
    cc="$(cygpath -m "$wrap/clang.cmd")"; cxx="$(cygpath -m "$wrap/clang++.cmd")"; ar="$n/llvm/bin/llvm-ar.exe" ;;
  *)
    for t in clang clang++; do
      printf '#!/bin/sh\nexec "%s/llvm/bin/%s" -target aarch64-linux-ohos --sysroot="%s/sysroot" -D__MUSL__ "$@"\n' "$ndk" "$t" "$ndk" >"$wrap/$t"
      chmod +x "$wrap/$t"
    done
    cc="$wrap/clang"; cxx="$wrap/clang++"; ar="$ndk/llvm/bin/llvm-ar" ;;
esac
features=phonon
if [ -n "$ORT_OHOS" ]; then
  # ORT_OHOS=<folder made by scripts/build-onnxruntime-harmony.sh>: the listening model, linked against that ONNX
  # Runtime. Its C++ runtime goes in whole too (the SDK's libc++_static, which has libc++abi in it), so the app
  # ships no libc++_shared.so beside the core.
  ORT_LIB_PATH="$ORT_OHOS/arm64-v8a/Release"
  case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) ORT_LIB_PATH="$(cygpath -m "$ORT_LIB_PATH")" ;; esac
  export ORT_LIB_PATH ORT_CXX_STDLIB=c++_static
  features=phonon,phonon-onnx
fi
CC_aarch64_unknown_linux_ohos="$cc" CXX_aarch64_unknown_linux_ohos="$cxx" AR_aarch64_unknown_linux_ohos="$ar" \
  CARGO_TARGET_AARCH64_UNKNOWN_LINUX_OHOS_LINKER="$cc" \
  cargo build -q --release --target aarch64-unknown-linux-ohos -p airband-ohos --features $features
libs=apps/harmony/entry/libs/arm64-v8a
mkdir -p "$libs"
cp "$rust/aarch64-unknown-linux-ohos/release/libairband_ohos.so" "$libs/"
cp "$generated/airband_radio.ets" apps/harmony/entry/src/main/ets/core/airband_radio.ets
[ "$1" = "--core" ] && exit 0
cd apps/harmony
if command -v hvigorw >/dev/null 2>&1; then
  hvigorw assembleHap --mode module -p product=default -p buildMode=debug --no-daemon
else
  echo "the core is built; hvigor (DevEco Studio's command-line tools) is not here to build the app" >&2
fi
